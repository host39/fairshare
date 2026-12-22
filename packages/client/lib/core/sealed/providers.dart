import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/ledger.dart';
import 'package:splitspends/core/log.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/sealed/database.dart';
import 'package:splitspends/core/sealed/keyring.dart';
import 'package:splitspends/core/sealed/sharing.dart';
import 'package:splitspends/core/sealed/sync.dart';
import 'package:splitspends/core/sealed/vault.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';
import 'package:splitspends/core/sync/reachability.dart';

/// The API without a response cache. Encrypted records have their own
/// on-device copy, and an old answer about keys looks like an attack.
final sealedApiProvider = Provider<ApiClient>((ref) {
  final api = ref.watch(apiClientProvider);
  return ApiClient(
    serverUrl: api.serverUrl,
    token: api.token,
    httpClient: ref.read(httpClientProvider),
    onReachability: api.onReachability,
    onUnauthorized: api.onUnauthorized,
    timeout: const Duration(minutes: 2),
  );
});

/// The vault of the signed-in account, whether or not it is encrypted.
final vaultProvider = Provider<Vault>((ref) {
  final account = ref.watch(meProvider.select((me) => me?.accountId));
  if (account == null) {
    throw const ApiError.needsServer('Encryption needs a server.');
  }
  return Vault(
    ref.watch(sealedApiProvider),
    ref.watch(keyRingProvider),
    account,
  );
});

/// The key of the signed-in encrypted account, null while it is locked.
final sealedKeysProvider = FutureProvider<String?>((ref) async {
  final account = ref.watch(
    sessionProvider.select((s) => s.value?.encryptedAccount),
  );
  if (account == null) return null;
  return (await ref.watch(keyRingProvider).read(account))?.keys;
});

/// Whether an encrypted account waits for its passphrase.
final lockedProvider = Provider<bool>(
  (ref) =>
      ref.watch(appModeProvider) == AppMode.encrypted &&
      ref.watch(sealedKeysProvider).hasValue &&
      ref.watch(sealedKeysProvider).value == null,
);

/// Overridden in tests.
final sealedDatabasesProvider = Provider<SealedDatabases>(
  (ref) => const SealedDatabases(),
);

final sealedDatabaseProvider = FutureProvider<Database>((ref) async {
  final account = ref.watch(
    sessionProvider.select((s) => s.value?.encryptedAccount),
  );
  final keys = await ref.watch(sealedKeysProvider.future);
  if (account == null || keys == null) {
    throw const ApiError.needsServer('Unlock your account first.');
  }
  final db = await ref.watch(sealedDatabasesProvider).open(account, keys);
  ref.onDispose(db.close);
  await _dropLooseFiles(db);
  Future<void> profile(Me? me) async {
    if (me?.id != account) return;
    await Stores.meta.record('profile').put(db, profileRecord(me!));
  }

  await profile(ref.read(meProvider));
  ref.listen(meProvider, (_, me) => profile(me));
  return db;
});

/// Deletes receipts whose expense was never saved.
Future<void> _dropLooseFiles(Database db) async {
  final used = {
    for (final e in await Stores.expenses.find(db)) e.value['receiptId'],
  };
  await Stores.files.delete(
    db,
    finder: Finder(filter: Filter.custom((r) => !used.contains(r.key))),
  );
}

/// The keys of encrypted groups.
final sharingProvider = FutureProvider<Sharing>((ref) async {
  final db = await ref.watch(sealedDatabaseProvider.future);
  final account = ref.watch(vaultProvider).account;
  return Sharing(
    ref.watch(sealedApiProvider),
    db,
    ref.watch(keyRingProvider),
    account,
    (await ref.watch(sealedKeysProvider.future))!,
  );
});

final sealedEngineProvider = FutureProvider<SealedSync>((ref) async {
  final db = await ref.watch(sealedDatabaseProvider.future);
  return SealedSync(
    ref.watch(sealedApiProvider),
    LocalLedger(() async => db, sealed: true),
    await ref.watch(sharingProvider.future),
    (await ref.watch(sealedKeysProvider.future))!,
  );
});

class SealedState {
  const SealedState({
    this.syncing = false,
    this.waiting = 0,
    this.joining = const [],
    this.error,
  });

  final bool syncing;

  /// Changes the server does not have yet.
  final int waiting;
  final List<Joining> joining;

  /// Why the last run stopped, unless the device was offline.
  final ApiError? error;
}

/// Syncs an unlocked account: on start, shortly after each change, every
/// half minute, and when the server is reachable again.
final sealedSyncProvider = NotifierProvider<SealedSyncer, SealedState>(
  SealedSyncer.new,
);

class SealedSyncer extends Notifier<SealedState> {
  Timer? _soon;
  Future<void>? _running;
  bool _again = false;
  bool _checked = false;

  @override
  SealedState build() {
    _checked = false;
    // Not `value`, which keeps the last database after it was closed.
    final Database database;
    switch (ref.watch(sealedDatabaseProvider)) {
      case AsyncData(isLoading: false, :final value):
        database = value;
      case _:
        return const SealedState();
    }
    // More often while the person waits to be let into a group.
    final every = Timer.periodic(const Duration(seconds: 10), (timer) {
      if (timer.tick % 3 == 0 || state.joining.isNotEmpty) sync();
    });
    ref.onDispose(() {
      every.cancel();
      _soon?.cancel();
    });
    ref.listen(reachabilityProvider, (was, now) {
      if (now && was == false) sync();
    });
    for (final store in sealedStores) {
      store.addOnChangesListener(database, _changed);
    }
    ref.onDispose(() {
      for (final store in sealedStores) {
        store.removeOnChangesListener(database, _changed);
      }
    });
    Future.microtask(sync);
    return const SealedState();
  }

  void _changed(Transaction _, List<Object?> _) {
    _soon?.cancel();
    _soon = Timer(const Duration(milliseconds: 400), sync);
  }

  /// Runs now, or once more after the run in progress. Errors end up in the
  /// state.
  Future<void> sync() {
    _again = _running != null;
    return _running ??= _loop().whenComplete(() => _running = null);
  }

  Future<void> _loop() async {
    do {
      _again = false;
      await _run();
    } while (_again && ref.mounted);
  }

  Future<void> _run() async {
    if (!ref.mounted) return;
    final before = state;
    state = SealedState(
      syncing: true,
      waiting: before.waiting,
      joining: before.joining,
      error: before.error,
    );
    try {
      if (!_checked && !await _standing()) return;
      _checked = true;
      final engine = await ref.read(sealedEngineProvider.future);
      final result = await engine.run();
      if (!ref.mounted) return;
      state = SealedState(waiting: result.waiting, joining: result.joining);
      if (result.changed) ref.read(ledgerVersionProvider.notifier).bump();
    } catch (error) {
      if (!ref.mounted) return;
      log('sealed.sync.failed', error: error);
      // Another device may have changed the key or turned encryption off.
      if (error is! ApiError || !error.isNetwork) _checked = false;
      final waiting = await ref.read(sealedAccountProvider).waiting();
      if (!ref.mounted) return;
      state = SealedState(
        waiting: waiting,
        joining: before.joining,
        error: switch (error) {
          ApiError(isNetwork: true) => null,
          ApiError() => error,
          _ => ApiError(status: 0, message: describeError(error)),
        },
      );
    }
  }

  /// Whether this device's key is still the account's.
  Future<bool> _standing() async {
    final vault = ref.read(vaultProvider);
    final standing = await vault.standing();
    if (standing == Standing.unlocked) {
      return true;
    }
    if (ref.mounted) {
      final account = ref.read(sealedAccountProvider);
      await (standing == Standing.locked ? account.lock() : account.end());
    }
    return false;
  }
}

final sealedAccountProvider = Provider<SealedAccount>(SealedAccount.new);

/// Locking and unlocking the signed-in account on this device.
class SealedAccount {
  SealedAccount(this._ref);

  final Ref _ref;

  Vault get _vault => _ref.read(vaultProvider);
  KeyRing get _ring => _ref.read(keyRingProvider);

  Future<void> unlock({String? passphrase, String? recovery}) async {
    await _vault.unlock(passphrase: passphrase, recovery: recovery);
    _ref.invalidate(sealedKeysProvider);
    await _ref.read(sealedKeysProvider.future);
  }

  /// How many changes the server does not have, 0 while locked.
  Future<int> waiting() async {
    try {
      return await (await _ref.read(sealedEngineProvider.future)).waiting();
    } on ApiError {
      return 0;
    }
  }

  /// Removes the key and the copy from this device.
  Future<void> lock() => _forget((kept) => kept?.locked);

  /// Encryption was turned off elsewhere, which its key proved.
  Future<void> end() => _forget((kept) => kept?.ended, isOff: true);

  /// The person says that they turned encryption off.
  Future<void> leave() => _forget((_) => null, isOff: true);

  Future<void> _forget(
    Kept? Function(Kept? kept) change, {
    bool isOff = false,
  }) async {
    final account = _vault.account;
    if (_ref.read(sealedDatabaseProvider).value case final database?) {
      await database.close();
    }
    await _ring.write(account, change(await _ring.read(account)));
    if (isOff) {
      final session = _ref.read(sessionProvider.notifier);
      await session.noteEncryption(on: false);
      await session.refresh();
    }
    _ref.invalidate(sealedKeysProvider);
    await _ref.read(sealedKeysProvider.future);
    await _ref.read(sealedDatabasesProvider).delete(account);
  }
}
