import 'dart:convert';

import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/log.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/sealed/database.dart';
import 'package:splitspends/core/sealed/keyring.dart';
import 'package:splitspends/core/sealed/sharing.dart';
import 'package:splitspends/core/sealed/sync.dart';
import 'package:splitspends/core/sealed/vault.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';
import 'package:splitspends/features/encryption/domain/records.dart';
import 'package:splitspends/features/sync/domain/import_payload.dart';

/// Where an account stands. A vault without [encrypted] is left over from a
/// switch that was interrupted.
typedef EncryptionStatus = ({
  bool encrypted,
  bool vault,
  String state,

  /// People who share a group or a balance, so the switch is refused.
  List<String> blockers,
});

/// Moves a whole account between readable and encrypted.
class EncryptionSwitch {
  EncryptionSwitch(this._api, this._vault, this._ring, this._databases);

  /// Without a response cache.
  final ApiClient _api;
  final Vault _vault;
  final KeyRing _ring;
  final SealedDatabases _databases;

  String get _account => _vault.account;

  Future<EncryptionStatus> status() async {
    final status = await _api.getData('/encryption', (d) => d as JsonMap);
    return (
      encrypted: status['encrypted'] as bool,
      vault: await _vault.exists,
      state: status['state'] as String,
      blockers: [
        for (final b in status['blockers'] as List)
          (b as Map)['name'] as String,
      ],
    );
  }

  /// Encrypts everything on this device, sends it, and then has the server
  /// delete what it can read. The vault exists and this device has its key.
  Future<void> turnOn() async {
    for (var attempt = 0; ; attempt++) {
      final now = await status();
      if (now.encrypted) return;
      if (now.blockers.isNotEmpty) {
        throw ApiError.conflict(
          'You still share a group or a balance with '
          '${now.blockers.join(', ')}.',
        );
      }
      await _api.delete('/encryption');
      await _seal();
      try {
        return await _api.post('/encryption/on', {'state': now.state});
      } on ApiError catch (error) {
        // Something changed on the server meanwhile, so read it again.
        if (error.code != 'CONFLICT' || attempt == 2) rethrow;
      }
    }
  }

  Future<void> _seal() async {
    final keys = (await _ring.read(_account))!.keys!;
    await _databases.delete(_account);
    final db = await _databases.open(_account, keys);
    try {
      final (readable, me) = await _read();
      await Stores.meta.record('profile').put(db, profileRecord(me.sealed));
      final ledger = LocalLedger(() async => db, sealed: true);
      final sharing = Sharing(_api, db, _ring, _account, keys);
      final groupIds = <String, String>{};
      for (final group in readable.groups) {
        final space = await sharing.draft();
        final id = groupIds[group['id'] as String] = space['id'] as String;
        await Stores.spaces.record(id).put(db, space);
      }
      final records = toRecords(
        readable,
        groupIds: groupIds,
        now: ledger.stamp(),
        newId: ledger.newId,
      );
      final receipts = {
        for (final e in records.expenses) ?e['receiptId'] as String?,
      };
      for (final id in receipts) {
        final bytes = await _api.getBytes('/receipts/$id');
        await Stores.files.record(id).put(db, {
          'id': id,
          'bytes': base64Encode(bytes),
        });
      }
      await db.transaction((txn) async {
        for (final (store, list) in [
          (Stores.people, records.people),
          (Stores.groups, records.groups),
          (Stores.expenses, records.expenses),
          (Stores.comments, records.comments),
          (Stores.categories, records.categories),
          (Stores.activity, records.activity),
        ]) {
          for (final record in list) {
            await store.record(record['id'] as String).put(txn, record);
          }
        }
      });
      final sent = await SealedSync(_api, ledger, sharing, keys).run();
      if (sent.waiting > 0) {
        throw const ApiError.conflict(
          'Not everything could be sent. Nothing changed, so try again.',
        );
      }
    } finally {
      await db.close();
    }
  }

  Future<(Readable, Me)> _read() async {
    Future<List<JsonMap>> all(
      String path, [
      Map<String, Object?> query = const {},
    ]) async {
      final items = <JsonMap>[];
      while (true) {
        final page = await _api.getList(
          path,
          (item) => item,
          query: {...query, 'limit': 200, 'offset': items.length},
        );
        items.addAll(page.items);
        if (page.items.isEmpty || items.length >= page.total) return items;
      }
    }

    final me = await _api.getData('/me', (d) => d as JsonMap);
    final expenses = await all('/expenses', {'includeDeleted': true});
    final readable = Readable(
      me: me['id'] as String,
      account: _account,
      groups: [
        ...await all('/groups'),
        ...await all('/groups', {'archived': true}),
      ],
      expenses: expenses,
      comments: [
        for (final e in expenses)
          if (e['commentCount'] != 0)
            ...await all('/expenses/${e['id']}/comments'),
      ],
      categories: await all('/categories'),
      friends: await all('/friends'),
      activity: await all('/activity'),
    );
    return (readable, Me.fromJson(me));
  }

  /// Gives everything in [ledger] back to the server, readable.
  Future<void> turnOff(
    LocalLedger ledger,
    Sharing sharing,
    SealedSync sync,
  ) async {
    final db = await ledger.db;
    final result = await sync.run();
    if (result.waiting > 0) {
      throw const ApiError.conflict('Wait until everything is synced.');
    }
    final groups = await ledger.groups(db);
    for (final group in groups) {
      if ((await sharing.seated(group['id'] as String)).length > 1) {
        throw ApiError.conflict(
          'Others still use the encrypted group ${group['name']}. Leave it, '
          'or delete it, first.',
        );
      }
    }
    final receipts = <String, String>{};
    final expenses = [
      for (final e in await ledger.expenses(db))
        if (!LocalLedger.isDeleted(e)) e,
    ];
    for (final e in expenses) {
      final id = e['receiptId'] as String?;
      if (id == null || receipts.containsKey(id)) continue;
      final bytes = await sync.receipt(id);
      receipts[id] = await _api.upload(
        '/encryption/receipts',
        field: 'file',
        bytes: bytes,
        filename: 'receipt',
        contentType: _pictureType(bytes),
        parse: (d) => (d as JsonMap)['id'] as String,
      );
    }
    final categories = [
      for (final c in await ledger.customCategories(db))
        if (c['shared'] != true) c,
    ];
    final own = {for (final c in categories) c['id']};
    final kept = {for (final e in expenses) e['id']};
    final body = buildImportRequest(
      meId: _account,
      people: [
        for (final p in (await ledger.people(db)).values) {...p, 'email': null},
      ],
      groups: groups,
      expenses: [
        for (final e in expenses)
          {
            ...e,
            'receiptId': receipts[e['receiptId']],
            if ('${e['category']}'.startsWith('custom.') &&
                !own.contains(e['category']))
              'category': 'general',
          },
      ],
      categories: categories,
    );
    await _api.post('/encryption/off', {
      ...body,
      'comments': [
        for (final c in await Stores.comments.find(db))
          if (kept.contains(c.value['expenseId']))
            {
              for (final key in const [
                'id',
                'expenseId',
                'userId',
                'body',
                'createdAt',
              ])
                key: c.value[key],
            },
      ],
    });
    try {
      await _vault.disable();
    } on ApiError catch (error) {
      // The account is readable again. The vault holds nothing any more and
      // the settings offer to finish.
      log('encryption.vault.left', error: error);
      await _ring.write(_account, null);
    }
  }

  static String _pictureType(List<int> bytes) => switch (bytes) {
    [0x89, 0x50, ...] => 'image/png',
    [0x52, 0x49, 0x46, 0x46, ...] => 'image/webp',
    [_, _, _, _, 0x66, 0x74, 0x79, 0x70, ...] => 'image/heic',
    _ => 'image/jpeg',
  };
}
