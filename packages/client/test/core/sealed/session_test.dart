import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:sembast/sembast_memory.dart';

import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/sealed/keyring.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/storage/local_db.dart';

/// Starts the app signed in to a server that says whether the account is
/// encrypted, on a device that keeps [kept] about it.
Future<ProviderContainer> _start({required bool says, Kept? kept}) async {
  final store = MemoryLocalStore(serverUrl: 'http://server.test');
  await store.writeToken('token');
  await store.writeAppMode(AppMode.connected.name);
  await KeyRing(store).write('account', kept);
  final db = await newDatabaseFactoryMemory().openDatabase('app');
  final container = ProviderContainer(
    overrides: [
      localStoreProvider.overrideWithValue(store),
      databaseProvider.overrideWith((_) => db),
      httpClientProvider.overrideWithValue(
        MockClient(
          (_) async => http.Response(
            jsonEncode({
              'data': {
                'id': 'person',
                'accountId': 'account',
                'name': 'Ada',
                'encrypted': says,
              },
            }),
            200,
          ),
        ),
      ),
    ],
  );
  addTearDown(container.dispose);
  await container.read(sessionProvider.future);
  await container.read(sealedKeysProvider.future);
  return container;
}

void main() {
  test('a server cannot make the app send readable expenses', () async {
    final container = await _start(
      says: false,
      kept: const Kept(keys: 'key', encrypted: true),
    );
    expect(container.read(appModeProvider), AppMode.encrypted);
    expect(container.read(meProvider)!.id, 'account');
    expect(container.read(lockedProvider), isFalse);
  });

  test('a key from a switch that never finished changes nothing', () async {
    final container = await _start(says: false, kept: const Kept(keys: 'key'));
    expect(container.read(appModeProvider), AppMode.connected);
    expect(container.read(meProvider)!.id, 'person');
  });

  test('an encrypted account waits for its passphrase', () async {
    final container = await _start(says: true);
    expect(container.read(appModeProvider), AppMode.encrypted);
    expect(container.read(lockedProvider), isTrue);
  });

  test('a browser never stores the key', () async {
    final store = MemoryLocalStore();
    final ring = KeyRing(store, persistent: false);
    await ring.write('account', const Kept(keys: 'secret', epoch: 3));
    expect(await store.readVault('account'), isNot(contains('secret')));
    expect((await ring.read('account'))!.keys, 'secret');
    final reloaded = (await KeyRing(store, persistent: false).read('account'))!;
    expect((reloaded.keys, reloaded.epoch), (null, 3));
  });
}
