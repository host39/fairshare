import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/ledger.dart';
import 'package:splitspends/core/mode.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/sealed/keyring.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/sealed/vault.dart';
import 'package:splitspends/features/encryption/data/encrypted_groups.dart';
import 'package:splitspends/features/encryption/data/encryption_switch.dart';

final encryptionProvider = Provider<Encryption>(Encryption.new);

final encryptionStatusProvider = FutureProvider.autoDispose<EncryptionStatus>(
  (ref) => ref.watch(encryptionProvider).status(),
);

/// Turning encryption on and off for the signed-in account.
class Encryption {
  Encryption(this._ref);

  final Ref _ref;

  Vault get _vault => _ref.read(vaultProvider);

  EncryptionSwitch get _switch => EncryptionSwitch(
    _ref.read(sealedApiProvider),
    _vault,
    _ref.read(keyRingProvider),
    _ref.read(sealedDatabasesProvider),
  );

  Future<EncryptionStatus> status() => _switch.status();

  Future<NewVault> prepare(String passphrase) => _vault.prepare(passphrase);

  /// Turns encryption on with [vault], or with the one an interrupted
  /// attempt left, which [passphrase] opens.
  Future<void> turnOn({NewVault? vault, String? passphrase}) async {
    final account = _vault.account;
    final ring = _ref.read(keyRingProvider);
    // A second try after the server took the vault finds its key here.
    if ((await ring.read(account))?.keys == null) {
      vault == null
          ? await _vault.unlock(passphrase: passphrase)
          : await _vault.create(vault);
    }
    await _switch.turnOn();
    // The server's word is not needed from here on.
    await _ref.read(sessionProvider.notifier).noteEncryption(on: true);
    await _ref.read(sessionProvider.notifier).refresh();
  }

  /// Deletes a vault that an interrupted switch left.
  Future<void> discard(String passphrase) async {
    await _vault.unlock(passphrase: passphrase);
    await _ref.read(sealedApiProvider).delete('/encryption');
    await _vault.disable();
    await _ref.read(sealedDatabasesProvider).delete(_vault.account);
  }

  Future<void> turnOff() async {
    final account = _vault.account;
    await _switch.turnOff(
      _ref.read(localLedgerProvider),
      await _ref.read(sharingProvider.future),
      await _ref.read(sealedEngineProvider.future),
    );
    if (_ref.read(sealedDatabaseProvider).value case final database?) {
      await database.close();
    }
    await _ref.read(sealedDatabasesProvider).delete(account);
    final session = _ref.read(sessionProvider.notifier);
    await session.noteEncryption(on: false);
    await session.refresh();
    _ref.read(ledgerVersionProvider.notifier).bump();
  }

  Future<String?> change({String? passphrase, bool renewRecovery = false}) =>
      _vault.change(passphrase: passphrase, renewRecovery: renewRecovery);
}

final encryptedGroupsProvider = FutureProvider<EncryptedGroups>(
  (ref) async => EncryptedGroups(
    ref.watch(sealedApiProvider),
    ref.watch(localLedgerProvider),
    await ref.watch(sharingProvider.future),
    await ref.watch(sealedEngineProvider.future),
  ),
);

/// This account's code.
final ownCodeProvider = FutureProvider.autoDispose<String>(
  (ref) async => (await ref.watch(encryptedGroupsProvider.future)).code(),
);

/// People who asked to join a group. Asked again after each sync.
final joinRequestsProvider = FutureProvider.autoDispose
    .family<List<User>, String>((ref, group) async {
      ref.listen(sealedSyncProvider, (was, now) {
        if ((was?.syncing ?? false) && !now.syncing) ref.invalidateSelf();
      });
      return (await ref.watch(encryptedGroupsProvider.future)).requests(group);
    });
