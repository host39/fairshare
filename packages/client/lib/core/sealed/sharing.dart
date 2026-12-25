import 'package:sembast/sembast.dart';

import 'package:fairshare/core/api/api_client.dart';
import 'package:fairshare/core/api/api_error.dart';
import 'package:fairshare/core/sealed/keyring.dart';
import 'package:fairshare/core/sealed/records.dart';
import 'package:fairshare/core/sealed/vault_error.dart';
import 'package:fairshare/core/storage/local_db.dart';

/// Someone's public key as the server gave it, and its code for the two
/// people to compare.
typedef PersonKey = ({String account, JsonMap key, String code, bool known});

/// The account's sharing key at `/api/auth/sharing` and the keys of its
/// groups. RSAuth checks what the server answers against the people whose
/// codes were compared, which is the account's `trust`.
class Sharing {
  Sharing(this._api, this._db, this._ring, this.account, this._keys);

  static const _path = '/api/auth/sharing';
  static final _own = Stores.meta.record('sharing');

  final ApiClient _api;
  final Database _db;
  final KeyRing _ring;
  final String account;
  final String _keys;

  Future<JsonMap> _load() async =>
      await _own.get(_db) as JsonMap? ?? await _fetch();

  Future<JsonMap> _fetch() async {
    final Map<String, Object?> sharing;
    try {
      sharing = await _api.getData(_path, (d) => d as JsonMap);
    } on ApiError catch (error) {
      if (error.status != 404) rethrow;
      return _create();
    }
    final seen = (await _ring.read(account))?.revision ?? 0;
    final opened = await ask('openSharing', {
      'sharing': sharing,
      'keys': _keys,
      'account': account,
      'seen': seen,
    }) as JsonMap;
    return _store(opened, sharing['revision']! as int);
  }

  Future<JsonMap> _create() async {
    // A device that saw the key does not make another because the server
    // says there is none.
    if (((await _ring.read(account))?.revision ?? 0) > 0) {
      throw ApiError.notFound('Sharing key');
    }
    final made = await ask('createSharing', {
      'account': account,
      'keys': _keys,
    }) as JsonMap;
    final revision = await _api.putData(
      _path,
      made['body'],
      (d) => (d as JsonMap)['revision'] as int,
    );
    return _store(made, revision);
  }

  Future<JsonMap> _store(JsonMap opened, int revision) async {
    final own = {
      'identity': opened['identity'],
      'trust': opened['trust'],
      'revision': revision,
    };
    await _own.put(_db, own);
    final kept = await _ring.read(account);
    if (kept != null) {
      await _ring.write(account, kept.copyWith(revision: revision));
    }
    return own;
  }

  /// Runs [change], which answers the new trust and a result, and saves the
  /// trust. Runs it again when another device saved in between.
  Future<T> _trusting<T>(
    Future<(Object? trust, T result)> Function(JsonMap own) change,
  ) async {
    var own = await _load();
    for (var attempt = 0; ; attempt++) {
      final (trust, result) = await change(own);
      if (same(trust, own['trust'])) return result;
      final body = await ask('saveSharing', {
        'identity': own['identity'],
        'keys': _keys,
        'trust': trust,
        'revision': own['revision'],
      });
      try {
        final revision = await _api.putData(
          _path,
          body,
          (d) => (d as JsonMap)['revision'] as int,
        );
        await _store({'identity': own['identity'], 'trust': trust}, revision);
        return result;
      } on ApiError catch (error) {
        if (error.code != 'SHARING_CONFLICT' || attempt == 3) rethrow;
        own = await _fetch();
      }
    }
  }

  /// Makes the sharing key on the first call.
  Future<void> prepare() => _load();

  /// The account's own code.
  Future<String> code() async {
    final own = await _load();
    final answer = await ask('keyCode', {
      'identity': own['identity'],
      'account': account,
    });
    return (answer as JsonMap)['code'] as String;
  }

  Future<PersonKey> person(String id) async {
    final key = await _api.getData('$_path/people/$id', (d) => d as JsonMap);
    final own = await _load();
    final answer = await ask('keyCode', {
      'key': key,
      'trust': own['trust'],
      'account': id,
    }) as JsonMap;
    return (
      account: id,
      key: key,
      code: answer['code'] as String,
      known: const {'accepted', 'verified'}.contains(answer['known']),
    );
  }

  /// Trusts [person]'s key from now on: the two people compared its code.
  Future<void> accept(PersonKey person) => _trusting(
    (own) async => (
      await ask('acceptKey', {
        'trust': own['trust'],
        'account': person.account,
        'key': person.key,
      }),
      null,
    ),
  );

  /// The groups the server says this account has the key of, with the epoch
  /// of each. One that is not accepted yet is an invitation.
  Future<Map<String, ({int epoch, bool accepted})>> groups() async {
    final list = await _api.getList('$_path/groups', (item) => item);
    return {
      for (final g in list.items)
        g['id'] as String: (
          epoch: g['epoch'] as int,
          accepted: g['accepted'] as bool,
        ),
    };
  }

  /// Takes the invitation to a group, whose key this device already opened.
  Future<void> enter(String id) => _api.post('$_path/groups/$id/accept');

  /// Lets the members invite this account again to a group it left.
  Future<void> rejoin(String id) async {
    try {
      await _api.post('$_path/groups/$id/rejoin');
    } on ApiError catch (error) {
      // It never left.
      if (error.status != 404) rethrow;
    }
  }

  /// A new group key. It works at once, and [announce] tells the server.
  Future<JsonMap> draft() async {
    final own = await _load();
    final made = await ask('createGroup', {
      'identity': own['identity'],
      'keys': _keys,
      'trust': own['trust'],
    }) as JsonMap;
    final group = made['group'] as JsonMap;
    return {
      'id': (group['header'] as Map)['group'],
      'personal': false,
      'cursor': 0,
      'epoch': 0,
      'group': group,
      'change': made['change'],
    };
  }

  Future<void> announce(JsonMap space) async {
    final id = space['id'] as String;
    if (!(await groups()).containsKey(id)) {
      await _api.post('$_path/groups', space['change']);
    }
    await _api.post('/sealed', {'id': id});
    await open(id);
  }

  Future<JsonMap> _state(String id) =>
      _api.getData('$_path/groups/$id', (d) => d as JsonMap);

  /// The accounts that are in the group or invited, without those who left it
  /// or refused.
  Future<Set<String>> present(String id) async =>
      ((await _state(id))['members'] as List).cast<String>().toSet();

  /// Reads and checks the group's key and keeps it in its space. Answers
  /// the members who left since the key was made.
  Future<List<String>> open(String id) async {
    final state = await _state(id);
    final opened = await _trusting((own) async {
      final opened = await ask('openGroup', {
        'identity': own['identity'],
        'trust': own['trust'],
        'id': id,
        'state': state,
      }) as JsonMap;
      return (opened['trust'], opened);
    });
    final group = opened['group'] as JsonMap;
    await _db.transaction((txn) async {
      final space = await Stores.spaces.record(id).get(txn);
      await Stores.spaces.record(id).put(txn, {
        'personal': false,
        'cursor': 0,
        ...?space,
        'id': id,
        'epoch': (group['header'] as Map)['epoch'],
        'group': group,
        'change': null,
        if (space?['kids'] case final List<Object?> kids)
          'kids': _since(kids, group),
      });
    });
    return (opened['departed'] as List).cast<String>();
  }

  /// [kids] and the keys of [group] that came after them.
  static List<Object?> _since(List<Object?> kids, JsonMap group) {
    final past = (group['past'] as List).cast<Map<String, Object?>>();
    final added = <Object?>[];
    Object? kid = (group['header'] as Map)['kid'];
    while (kid != null && !kids.contains(kid) && !added.contains(kid)) {
      added.add(kid);
      kid = past.where((p) => p['nextKid'] == kid).firstOrNull?['kid'];
    }
    return [...kids, ...added];
  }

  /// The accounts that the group's key was made for.
  Future<Set<String>> seated(String id) async {
    final space = await Stores.spaces.record(id).get(_db);
    return {
      for (final m in _members(space?['group'] as Map?)) m['account'] as String,
    };
  }

  static List<Map<String, Object?>> _members(Map<Object?, Object?>? group) =>
      (((group?['header'] as Map?)?['members'] as List?) ?? const [])
          .cast<Map<String, Object?>>();

  /// Gives [add] the group's key, and makes a new key without [remove].
  /// Everyone manages the group, as in groups that are not encrypted.
  Future<void> seat(
    String id, {
    PersonKey? add,
    Set<String> remove = const {},
  }) async {
    for (var attempt = 0; ; attempt++) {
      final gone = {...remove, ...await open(id)};
      final group = (await Stores.spaces.record(id).get(_db))!['group'] as Map;
      final seats = [
        for (final m in _members(group))
          if (!gone.contains(m['account']) && m['account'] != add?.account)
            m['account'] as String,
      ];
      final own = await _load();
      final changed = await ask('changeGroup', {
        'group': group,
        'identity': own['identity'],
        'keys': _keys,
        'trust': own['trust'],
        'seats': [
          for (final member in seats)
            {
              'account': member,
              'key': (await person(member)).key,
              'manager': true,
            },
          if (add != null)
            {'account': add.account, 'key': add.key, 'manager': true},
        ],
      });
      try {
        await _api.send(
          'PUT',
          '$_path/groups/$id',
          payload: (changed as JsonMap)['change'],
        );
      } on ApiError catch (error) {
        // Another member changed the group first.
        if (error.code != 'SHARING_CONFLICT' || attempt == 3) rethrow;
        continue;
      }
      await open(id);
      return;
    }
  }

  /// Leaves the group, or refuses its invitation.
  Future<void> leave(String id) => _api.post('$_path/groups/$id/leave');
}
