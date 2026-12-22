import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/routes.dart';
import 'package:splitspends/core/sealed/sharing.dart';
import 'package:splitspends/core/sealed/sync.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';
import 'package:splitspends/features/encryption/domain/records.dart';

/// Letting people into encrypted groups. The server passes the requests on,
/// and only the members' devices hand out the key.
class EncryptedGroups {
  EncryptedGroups(this._api, this._ledger, this._sharing, this._sync);

  final ApiClient _api;
  final LocalLedger _ledger;
  final Sharing _sharing;
  final SealedSync _sync;

  /// This account's code, for others to compare.
  Future<String> code() => _sharing.code();

  /// A link with this account's code in it, so whoever opens it can check
  /// the server's answers.
  Future<({String url, String expiresAt})> invite(String group) async {
    final code = await _sharing.code();
    final space = await Stores.spaces.record(group).get(await _ledger.db);
    // The server has to know the group first.
    if (space?['change'] != null) await _sync.run();
    final invite = await _api.postData(
      '/sealed/$group/invites',
      null,
      (d) => d as JsonMap,
    );
    final server = normalizeServerUrl(_api.serverUrl);
    final path = Routes.join(
      invite['token'] as String,
      manager: _sharing.account,
      code: code.replaceAll(' ', ''),
    );
    return (url: '$server$path', expiresAt: invite['expiresAt'] as String);
  }

  Future<void> endLinks(String group) => _api.delete('/sealed/$group/invites');

  /// People who asked to join and are not in the group yet.
  Future<List<User>> requests(String group) async {
    final db = await _ledger.db;
    final space = await Stores.spaces.record(group).get(db);
    if (space == null || space['change'] != null) return const [];
    final members = LocalLedger.memberIds(await _ledger.group(group, db));
    final people = await _api.getList('/sealed/$group/members', User.fromJson);
    return [
      for (final person in people.items)
        if (!members.contains(person.id)) person,
    ];
  }

  Future<PersonKey> key(String account) => _sharing.person(account);

  /// Lets [person] in, whose [key] the member compared. They take the place
  /// of [replaces], someone who was in the group by name only.
  Future<void> approve(
    String group,
    User person,
    PersonKey key, {
    String? replaces,
  }) async {
    await _sync.run();
    await _sharing.accept(key);
    if (!(await _sharing.seated(group)).contains(person.id)) {
      await _sharing.seat(group, add: key);
    }
    final db = await _ledger.db;
    await db.transaction((txn) async {
      if (replaces != null) {
        final place = (await _ledger.people(txn))[replaces];
        if (place == null || place['account'] == true) {
          throw const ApiError.conflict('Choose someone without an account.');
        }
        await _replace(txn, group, {replaces: person.id});
      }
      await Stores.people.record(person.id).put(txn, {
        'id': person.id,
        'name': person.displayName,
        'avatarColor': person.avatarColor,
        'account': true,
        'shared': true,
        'createdAt': _ledger.stamp(),
      });
      final g = await _ledger.group(group, txn);
      final people = ((g['people'] as List?) ?? const []).cast<JsonMap>();
      await Stores.groups.record(group).put(txn, {
        ...g,
        'memberIds': {...LocalLedger.memberIds(g), person.id}.toList(),
        'people': [
          for (final p in people)
            if (p['id'] != person.id) p,
        ],
        'updatedAt': _ledger.stamp(),
      });
      await _ledger.record(
        txn,
        'group.member-added',
        groupId: group,
        data: {
          'groupName': g['name'],
          'targetName': person.displayName,
          'targetId': person.id,
        },
        involved: [person.id],
      );
    });
    await _sync.run();
  }

  Future<void> _replace(
    DatabaseClient txn,
    String group,
    Map<String, String> ids,
  ) async {
    final here = Finder(filter: Filter.equals('groupId', group));
    for (final store in [Stores.expenses, Stores.comments, Stores.activity]) {
      for (final record in await store.find(txn, finder: here)) {
        final renamed = renameIds(record.value, ids);
        if (store == Stores.expenses) renamed['updatedAt'] = _ledger.stamp();
        await record.ref.put(txn, renamed);
      }
    }
    final g = await _ledger.group(group, txn);
    await Stores.groups.record(group).put(txn, renameIds(g, ids));
  }

  Future<void> decline(String group, String account) async {
    // A member who left before their key was taken away still has one.
    if ((await _sharing.seated(group)).contains(account)) {
      await _sharing.seat(group, remove: {account});
    }
    await _api.delete('/sealed/$group/members/$account');
  }

  /// Asks to join the group behind [token], a link of [manager] whose key
  /// has [code]. Answers the manager's name.
  Future<String> join(String token, String manager, String code) async {
    final answer = await _api.postData('/sealed/join', {
      'token': token,
    }, (d) => d as JsonMap);
    final key = await _sharing.person(manager);
    if (answer['inviterId'] != manager || !sameCode(key.code, code)) {
      final space = (answer['space'] as Map)['id'];
      await _api.delete('/sealed/$space/members/${_sharing.account}');
      throw const ApiError.conflict(
        'The key on the server is not the one in this link, so nothing was '
        'shared. Ask for a new link, and tell whoever runs the server.',
      );
    }
    await _sharing.accept(key);
    return answer['inviterName'] as String;
  }

  /// Withdraws a request, or refuses a group.
  Future<void> withdraw(String group) =>
      _api.delete('/sealed/$group/members/${_sharing.account}');

  /// Someone in [group] whose code this account never compared.
  Future<User> member(String group, String account) async {
    final people = await _api.getList('/sealed/$group/members', User.fromJson);
    return people.items.firstWhere(
      (p) => p.id == account,
      orElse: () => throw ApiError.notFound('Member'),
    );
  }

  Future<void> trust(PersonKey key) => _sharing.accept(key);
}

/// Codes are shown in groups of digits and sent without the spaces.
bool sameCode(String a, String b) {
  String digits(String code) => code.replaceAll(RegExp(r'\D'), '');
  return digits(a).length == 30 && digits(a) == digits(b);
}
