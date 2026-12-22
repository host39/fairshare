import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:sembast/sembast_memory.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/sealed/database.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/features/auth/data/remote_auth_repository.dart';
import 'package:splitspends/features/auth/domain/auth_repository.dart';
import 'package:splitspends/features/encryption/data/encrypted_groups.dart';
import 'package:splitspends/features/encryption/data/providers.dart';
import 'package:splitspends/features/expenses/data/providers.dart';
import 'package:splitspends/features/expenses/domain/expenses_repository.dart';
import 'package:splitspends/features/groups/data/providers.dart';
import 'package:splitspends/features/groups/domain/groups_repository.dart';

import 'mailbox.dart';

class _Databases implements SealedDatabases {
  _Databases(this._factory);

  final DatabaseFactory _factory;

  @override
  Future<Database> open(String account, String keys) =>
      _factory.openDatabase(account);

  @override
  Future<void> delete(String account) => _factory.deleteDatabase(account);
}

/// One installation of the app: its providers, on databases in memory.
class Device {
  Device._(this.container);

  final ProviderContainer container;

  static Future<Device> signIn(
    String url,
    Mailbox mailbox,
    String email,
    String name, {
    http.Client? through,
  }) async {
    final client = through ?? http.Client();
    final auth = RemoteAuthRepository(client);
    final mail = mailbox.code(email);
    await auth.requestCode(url, email);
    final signedIn = await auth.verifyCode(url, email, await mail);
    var me = (await auth.join(url, signedIn.token) as Joined).me;
    if (signedIn.isNew) me = await auth.setName(url, signedIn.token, name);

    final factory = newDatabaseFactoryMemory();
    final container = ProviderContainer(
      retry: (_, _) => null,
      overrides: [
        localStoreProvider.overrideWithValue(MemoryLocalStore(serverUrl: url)),
        httpClientProvider.overrideWithValue(client),
        databaseProvider.overrideWith((_) => factory.openDatabase('app')),
        // Reopening finds the same data, as a file would.
        sealedDatabasesProvider.overrideWithValue(_Databases(factory)),
      ],
    );
    await container.read(sessionProvider.future);
    await container
        .read(sessionProvider.notifier)
        .signIn(token: signedIn.token, me: me);
    container
      ..listen(sealedKeysProvider, (_, _) {})
      ..listen(sealedDatabaseProvider, (_, _) {})
      ..listen(sealedSyncProvider, (_, _) {});
    return Device._(container);
  }

  Me get me => container.read(meProvider)!;
  AppMode get mode => container.read(appModeProvider);
  ApiClient get api => container.read(sealedApiProvider);
  GroupsRepository get groups => container.read(groupsRepositoryProvider);
  ExpensesRepository get expenses => container.read(expensesRepositoryProvider);
  Encryption get encryption => container.read(encryptionProvider);
  Future<EncryptedGroups> get sharing =>
      container.read(encryptedGroupsProvider.future);
  SealedState get state => container.read(sealedSyncProvider);

  Future<void> sync() async {
    await container.read(sealedDatabaseProvider.future);
    await container.read(sealedSyncProvider.notifier).sync();
    if (state.error case final error?) throw error;
  }

  /// Turns encryption on and answers the recovery key.
  Future<String> encrypt(String passphrase) async {
    final vault = await encryption.prepare(passphrase);
    await encryption.turnOn(vault: vault);
    await sync();
    return vault.recovery;
  }

  void dispose() => container.dispose();
}
