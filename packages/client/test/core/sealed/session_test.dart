import 'dart:convert';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:sembast/sembast_memory.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/sealed/keyring.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/storage/local_db.dart';

JsonMap _profile({
  required bool encrypted,
  String? account = 'account',
  String email = 'ada@example.com',
}) => {
  'id': 'person',
  'accountId': ?account,
  'email': email,
  'name': 'Ada',
  'encrypted': encrypted,
};

/// Starts the app signed in to a server that says whether the account is
/// encrypted, on a device that keeps [kept] about it. What the server says
/// can change with [answer].
Future<ProviderContainer> _start({
  required bool says,
  Kept? kept,
  JsonMap Function()? answer,
}) async {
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
            jsonEncode({'data': answer?.call() ?? _profile(encrypted: says)}),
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
    var profile = _profile(encrypted: true);
    final container = await _start(
      says: true,
      kept: const Kept(keys: 'key'),
      answer: () => profile,
    );
    final session = container.read(sessionProvider.notifier);
    for (final lie in [
      _profile(encrypted: false),
      _profile(encrypted: false, account: 'another'),
      _profile(encrypted: false, account: null),
    ]) {
      profile = lie;
      if (lie['accountId'] == 'account') {
        await session.refresh();
      } else {
        await expectLater(session.refresh(), throwsA(isA<ApiError>()));
      }
      expect(container.read(appModeProvider), AppMode.encrypted);
      container.invalidate(sessionProvider);
      await container.read(sessionProvider.future);
      expect(container.read(appModeProvider), AppMode.encrypted);
      expect(container.read(meProvider)!.id, 'account');
      expect(container.read(lockedProvider), isFalse);
    }
  });

  test('a device remembers an encrypted account after signing out', () async {
    final container = await _start(says: true);
    // It was never unlocked here.
    expect(container.read(lockedProvider), isTrue);
    final session = container.read(sessionProvider.notifier);
    await session.signOut();
    Me me(JsonMap json) => Me.fromJson(json);
    // Also when the server gives the account another id.
    for (final account in ['account', 'another']) {
      final recognized = await session.recognize(
        'http://server.test',
        me(_profile(encrypted: false, account: account)),
        email: 'Ada@example.com',
      );
      expect(recognized.encrypted, isTrue);
    }
    await expectLater(
      session.recognize(
        'http://server.test',
        me(_profile(encrypted: false, account: 'b', email: 'b@example.com')),
        email: 'ada@example.com',
      ),
      throwsA(isA<ApiError>()),
    );
    // A link does not say whose it is.
    await expectLater(
      session.recognize(
        'http://server.test',
        me(_profile(encrypted: false, account: 'b', email: 'b@example.com')),
      ),
      throwsA(isA<ApiError>()),
    );
    final other = await session.recognize(
      'http://server.test',
      me(_profile(encrypted: false, account: 'b', email: 'b@example.com')),
      email: 'b@example.com',
    );
    expect(other.encrypted, isFalse);
  });

  test('an earlier vault is refused after encryption ended', () {
    expect(const Kept(keys: 'key', epoch: 3).ended.epoch, 4);
    expect(const Kept(keys: 'key', epoch: 3).ended.keys, isNull);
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
