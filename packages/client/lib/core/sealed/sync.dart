import 'dart:convert';
import 'dart:typed_data';

import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/log.dart';
import 'package:splitspends/core/sealed/records.dart';
import 'package:splitspends/core/sealed/sharing.dart';
import 'package:splitspends/core/sealed/vault_error.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';

/// A group this account asked to join and cannot read yet. [manager] gave it
/// the key, but their code was never compared.
typedef Joining = ({String space, String? manager});

typedef SyncResult = ({
  /// Something arrived.
  bool changed,

  /// Changes the server does not have yet.
  int waiting,
  List<Joining> joining,
});

typedef _Change = ({
  String space,
  RecordKind kind,
  String id,
  String key,
  int version,

  /// Null deletes it.
  JsonMap? value,
});

/// Keeps the records of an encrypted account the same on its devices and
/// those of its groups. What a screen shows are the plain records of the
/// on-device ledger; each is compared with the server's last copy (its
/// shadow) to find what changed here.
class SealedSync {
  SealedSync(this._api, this._ledger, this._sharing, this._keys);

  static const _batch = 100;

  final ApiClient _api;
  final LocalLedger _ledger;
  final Sharing _sharing;
  final String _keys;

  String get _account => _sharing.account;

  Future<SyncResult> run() async {
    final db = await _ledger.db;
    for (final space in await Stores.spaces.find(db)) {
      if (space.value['change'] != null) await _sharing.announce(space.value);
    }
    final spaces = (await _api.getList('/sealed', (item) => item)).items;
    final groups = await _sharing.groups();
    final joining = <Joining>[];
    var changed = await _dropMissing({for (final s in spaces) s['id']});
    for (final space in spaces) {
      final id = space['id'] as String;
      final personal = space['personal'] as bool;
      if (personal) {
        if (id != _account) continue;
        await _known(id);
      } else {
        final epoch = groups[id];
        if (epoch == null) {
          joining.add((space: id, manager: null));
          continue;
        }
        final known = await Stores.spaces.record(id).get(db);
        try {
          if (known?['epoch'] != epoch) await _rekey(id);
        } on ApiError catch (error) {
          if (error.field == null || !error.code.startsWith('VAULT_')) rethrow;
          joining.add((space: id, manager: error.field));
          continue;
        }
      }
      changed = await _pull(id, space['revision'] as int) || changed;
      if (!personal && await _someoneLeft(id)) await _rekey(id);
    }
    if (await _ledger.runRecurring() > 0) changed = true;
    changed = await _push() || changed;
    return (changed: changed, waiting: await waiting(), joining: joining);
  }

  Future<void> _known(String id) async {
    final record = Stores.spaces.record(id);
    final db = await _ledger.db;
    if (await record.exists(db)) return;
    await record.put(db, {'id': id, 'personal': true, 'cursor': 0});
  }

  /// Opens the group's key, and replaces it when someone left.
  Future<void> _rekey(String id) async {
    final departed = await _sharing.open(id);
    if (departed.isNotEmpty) {
      await _sharing.seat(id, remove: departed.toSet());
    }
  }

  /// Whether an account has the group's key without being a member. They
  /// left, or were let in a moment ago.
  Future<bool> _someoneLeft(String id) async {
    final group = await Stores.groups.record(id).get(await _ledger.db);
    return group != null &&
        !LocalLedger.memberIds(group)
            .toSet()
            .containsAll(await _sharing.seated(id));
  }

  // ------------------------------------------------------------------ leaving

  /// Drops groups this account is no longer in.
  Future<bool> _dropMissing(Set<Object?> listed) async {
    var dropped = false;
    for (final space in await Stores.spaces.find(await _ledger.db)) {
      if (listed.contains(space.key) || space.value['change'] != null) continue;
      await drop(space.key);
      dropped = true;
    }
    return dropped;
  }

  Future<void> drop(String space) async {
    final db = await _ledger.db;
    await db.transaction((txn) async {
      final here = Finder(filter: Filter.equals('groupId', space));
      for (final store in [Stores.expenses, Stores.comments, Stores.activity]) {
        await store.delete(txn, finder: here);
      }
      await Stores.shadows.delete(
        txn,
        finder: Finder(filter: Filter.equals('space', space)),
      );
      await Stores.groups.record(space).delete(txn);
      await Stores.spaces.record(space).delete(txn);
      final known = {
        for (final g in await Stores.groups.find(txn))
          for (final p in (g.value['people'] as List? ?? const []))
            (p as Map)['id'],
      };
      await Stores.people.delete(
        txn,
        finder: Finder(
          filter: Filter.custom(
            (r) => r['shared'] == true && !known.contains(r.key),
          ),
        ),
      );
    });
  }

  // -------------------------------------------------------------------- pull

  Future<Object> _holder(String space) async {
    if (space == _account) return {'keys': _keys};
    final record = await Stores.spaces.record(space).get(await _ledger.db);
    return {'group': record!['group']};
  }

  Future<bool> _pull(String space, int revision) async {
    final db = await _ledger.db;
    var changed = false;
    while (true) {
      final known = await Stores.spaces.record(space).get(db);
      final cursor = known!['cursor'] as int;
      if (cursor >= revision) return changed;
      final page = await _api.getData(
        '/sealed/$space/records',
        (d) => d as JsonMap,
        query: {'after': cursor, 'limit': 200},
      );
      final records = (page['records'] as List).cast<JsonMap>();
      changed = await _apply(space, records) || changed;
      if (records.isNotEmpty) {
        await Stores.spaces.record(space).update(db, {
          'cursor': records.last['revision'],
        });
      }
      if (page['more'] != true) return changed;
    }
  }

  Future<List<Map<String, Object?>>> _open(
    String space,
    List<JsonMap> records,
  ) async {
    Future<List<Map<String, Object?>>> attempt() async => ((await ask('open', {
      'holder': await _holder(space),
      'records': [
        for (final r in records)
          {'id': r['id'], 'kid': r['kid'], 'sealed': r['sealed']},
      ],
    })) as List).cast<Map<String, Object?>>();
    final opened = await attempt();
    final replaced = opened.any(
      (r) => (r['error'] as Map?)?['name'] == 'OtherKey',
    );
    if (!replaced || space == _account) return opened;
    // Written under a key newer than the one read a moment ago.
    await _rekey(space);
    return attempt();
  }

  /// Takes over [records] from the server, merged with what changed here.
  Future<bool> _apply(String space, List<JsonMap> records) async {
    final values = {
      for (final r in await _open(space, [
        for (final r in records)
          if (r['sealed'] != null) r,
      ]))
        r['id']: r['value'],
    };
    final db = await _ledger.db;
    var changed = false;
    await db.transaction((txn) async {
      for (final record in records) {
        final id = record['id'] as String;
        final shadow = Stores.shadows.record('$space/$id');
        final before = await shadow.get(txn);
        final version = record['version'] as int;
        if (before != null && (before['version'] as int) >= version) continue;
        RecordKind? kind;
        JsonMap? theirs;
        if (record['sealed'] == null) {
          kind = RecordKind.parse(before?['type']);
        } else if (values[id] case {
          'type': final type,
          'value': final Map<Object?, Object?> v,
        }) {
          kind = RecordKind.parse(type);
          theirs = v.cast<String, Object?>();
          if (kind == null ||
              !sound(kind, theirs, id: id, space: space, account: _account)) {
            kind = null;
          }
        }
        if (kind == null) {
          // Unreadable, from a newer app, or deleted before it was seen.
          // Its version is kept, so nothing here overwrites it.
          if (record['sealed'] != null) log('sealed.record.skipped');
          await shadow.put(txn, {
            'type': null,
            'base': null,
            ...?before,
            'space': space,
            'id': id,
            'version': version,
          });
          continue;
        }
        final key = theirs?['id'] as String? ?? before!['key'] as String;
        final base = before?['base'] as Map?;
        final stored = kind.store.record(key);
        final mine = await stored.get(txn);
        final result = same(mine, base)
            ? theirs
            : merge(kind, base?.cast(), mine, theirs);
        if (!same(result, mine)) {
          changed = true;
          result == null
              ? await stored.delete(txn)
              : await stored.put(txn, result);
        }
        await shadow.put(txn, {
          'space': space,
          'id': id,
          'type': kind.name,
          'key': key,
          'version': version,
          'base': theirs,
        });
        if (result != null) await _adopt(txn, kind, result);
      }
    });
    return changed;
  }

  /// Keeps the people and the category that came inside a shared record.
  Future<void> _adopt(
    DatabaseClient txn,
    RecordKind kind,
    JsonMap record,
  ) async {
    Future<void> put(RecordKind kind, Map<Object?, Object?> value) async {
      final here = kind.store.record(value['id']! as String);
      final known = await here.get(txn);
      if (known != null && known['shared'] != true) return;
      await here.put(txn, {
        'createdAt': record['createdAt'],
        ...value.cast<String, Object?>(),
        'shared': true,
      });
    }

    if (kind == RecordKind.group) {
      for (final person in (record['people'] as List).cast<JsonMap>()) {
        if (person['id'] != _account) await put(RecordKind.person, person);
      }
    }
    if (record['customCategory'] case final Map<Object?, Object?> category
        when kind == RecordKind.expense &&
            category['id'] is String &&
            category['name'] is String) {
      await put(RecordKind.category, category);
    }
  }

  // -------------------------------------------------------------------- push

  /// A group with everyone it names, so other members can show them. People
  /// who left stay, because expenses still name them.
  Future<void> _completeGroups(DatabaseClient txn) async {
    final directory = await _ledger.directory(txn);
    for (final record in await Stores.groups.find(txn)) {
      final group = record.value;
      final people = {
        for (final p in (group['people'] as List? ?? const []).cast<JsonMap>())
          p['id']: p,
      };
      for (final id in LocalLedger.memberIds(group)) {
        final person = directory[id];
        if (person == null || (people.containsKey(id) && id != _account)) {
          continue;
        }
        people[id] = {
          'id': id,
          'name': id == _account
              ? (await _ledger.me(txn)).displayName
              : person['name'],
          'avatarColor': person['avatarColor'],
          'account': id == _account || person['status'] == 'active',
        };
      }
      final list = people.values.toList();
      if (!same(list, group['people'])) {
        await record.ref.put(txn, {...group, 'people': list});
      }
    }
  }

  /// How many changes the server does not have.
  Future<int> waiting() async {
    final (:ready, :held) = await _changes();
    return ready.length + held;
  }

  /// What can be sent, and how many changes are held until their group's key
  /// is on the server.
  Future<({List<_Change> ready, int held})> _changes() async {
    final db = await _ledger.db;
    return db.transaction((txn) async {
      await _completeGroups(txn);
      final spaces = {
        for (final s in await Stores.spaces.find(txn))
          if (s.value['change'] == null) s.key,
      };
      final shadows = {
        for (final s in await Stores.shadows.find(txn)) s.key: s.value,
      };
      final present = <String>{};
      final changes = <_Change>[];
      var held = 0;
      for (final kind in RecordKind.values) {
        for (final record in await kind.store.find(txn)) {
          final space = spaceOf(kind, record.value, _account);
          final id = kind.id(record.key);
          present.add('$space/$id');
          final shadow = shadows['$space/$id'];
          if (space == null || same(record.value, shadow?['base'])) continue;
          if (!spaces.contains(space)) {
            held++;
            continue;
          }
          changes.add((
            space: space,
            kind: kind,
            id: id,
            key: record.key,
            version: shadow?['version'] as int? ?? 0,
            value: record.value,
          ));
        }
      }
      for (final MapEntry(:key, value: shadow) in shadows.entries) {
        if (shadow['base'] == null || present.contains(key)) continue;
        changes.add((
          space: shadow['space'] as String,
          kind: RecordKind.parse(shadow['type'])!,
          id: shadow['id'] as String,
          key: shadow['key'] as String,
          version: shadow['version'] as int,
          value: null,
        ));
      }
      return (ready: changes, held: held);
    });
  }

  /// Sends what changed here. A change that lost against another device's is
  /// merged and sent again.
  Future<bool> _push() async {
    var changed = false;
    for (var round = 0; round < 5; round++) {
      final changes = (await _changes()).ready;
      if (changes.isEmpty) break;
      final bySpace = <String, List<_Change>>{};
      for (final change in changes) {
        (bySpace[change.space] ??= []).add(change);
      }
      for (final MapEntry(key: space, value: list) in bySpace.entries) {
        for (var at = 0; at < list.length; at += _batch) {
          final part = list.skip(at).take(_batch).toList();
          try {
            changed = await _send(space, part) || changed;
          } on ApiError catch (error) {
            if (error.code != 'ENCRYPTION_KEY_REPLACED' || space == _account) {
              rethrow;
            }
            await _rekey(space);
          }
        }
      }
    }
    return changed;
  }

  Future<bool> _send(String space, List<_Change> part) async {
    final db = await _ledger.db;
    final values = <String, JsonMap>{
      for (final c in part)
        if (c.value != null) c.id: await _withReceipt(c),
    };
    final holder = await _holder(space);
    final sealed = ((await ask('seal', {
      'holder': holder,
      'records': [
        for (final c in part)
          if (values[c.id] case final value?)
            {
              'id': c.id,
              'value': {'type': c.kind.name, 'value': value},
            },
      ],
    })) as List).cast<Map<String, Object?>>();
    final byId = {for (final s in sealed) s['id']: s};
    final kid = await _kid(space);
    final answer = await _api.postData('/sealed/$space/records', {
      'records': [
        for (final c in part)
          {
            'id': c.id,
            'version': c.version,
            'kid': byId[c.id]?['kid'] ?? kid,
            'sealed': ?byId[c.id]?['sealed'],
          },
      ],
    }, (d) => d as JsonMap);
    final sent = {for (final c in part) c.id: c};
    final unused = <String>[];
    await db.transaction((txn) async {
      for (final saved in (answer['saved'] as List).cast<JsonMap>()) {
        final change = sent[saved['id']]!;
        final shadow = Stores.shadows.record('$space/${change.id}');
        final old = ((await shadow.get(txn))?['base'] as Map?)?['receiptId'];
        if (old != null && old != values[change.id]?['receiptId']) {
          unused.add(old as String);
        }
        await shadow.put(txn, {
          'space': space,
          'id': change.id,
          'type': change.kind.name,
          'key': change.key,
          'version': saved['version'],
          'base': values[change.id],
        });
      }
    });
    for (final file in unused) {
      await _api.delete('/sealed/$space/files/$file');
    }
    final conflicts = (answer['conflicts'] as List).cast<JsonMap>();
    return conflicts.isNotEmpty && await _apply(space, conflicts);
  }

  Future<String> _kid(String space) async {
    if (space == _account) return _keys.split('.').first;
    final record = await Stores.spaces.record(space).get(await _ledger.db);
    return ((record!['group'] as Map)['header'] as Map)['kid'] as String;
  }

  // ---------------------------------------------------------------- receipts

  /// The expense of [change], with its new receipt sent first.
  Future<JsonMap> _withReceipt(_Change change) async {
    final value = change.value!;
    final id = value['receiptId'] as String?;
    if (change.kind != RecordKind.expense || id == null) return value;
    final db = await _ledger.db;
    final file = await Stores.files.record(id).get(db);
    if (file == null) return value;
    final sealed = await askFile('sealFile', {
      'holder': await _holder(change.space),
      'id': id,
    }, data: base64Decode(file['bytes'] as String));
    final kid = (sealed.value! as Map)['kid'] as String;
    final path = '/sealed/${change.space}/files/$id';
    // Left by an attempt whose answer got lost, under a nonce of its own.
    await _api.delete(path);
    await _api.putBytes(path, sealed.data, query: {'kid': kid});
    return db.transaction((txn) async {
      final stored = Stores.expenses.record(value['id'] as String);
      final now = await stored.get(txn);
      if (now?['receiptId'] == id) {
        await stored.put(txn, {...now!, 'receiptKid': kid});
      }
      await Stores.files.record(id).delete(txn);
      return {...value, 'receiptKid': kid};
    });
  }

  /// The picture of the receipt [id].
  Future<Uint8List> receipt(String id) async {
    final db = await _ledger.db;
    final file = await Stores.files.record(id).get(db);
    if (file != null) return base64Decode(file['bytes'] as String);
    final expense = await Stores.expenses.findFirst(
      db,
      finder: Finder(filter: Filter.equals('receiptId', id)),
    );
    if (expense == null) throw ApiError.notFound('Receipt');
    final space = expense.value['groupId'] as String? ?? _account;
    final sealed = await _api.getBytes('/sealed/$space/files/$id');
    final opened = await askFile('openFile', {
      'holder': await _holder(space),
      'id': id,
      'kid': expense.value['receiptKid'],
    }, data: sealed);
    return opened.data;
  }
}
