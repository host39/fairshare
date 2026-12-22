import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/sealed/sharing.dart';
import 'package:splitspends/core/sealed/sync.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';
import 'package:splitspends/features/groups/data/local_groups_repository.dart';

/// Encrypted groups: the on-device rules, plus who has the group's key.
/// Everything works offline except deleting a group and removing someone who
/// has an account.
class SealedGroupsRepository extends LocalGroupsRepository {
  SealedGroupsRepository(this._ledger, this._api, this._engine)
    : super(_ledger);

  final LocalLedger _ledger;
  final ApiClient _api;
  final Future<({Sharing sharing, SealedSync sync})> Function() _engine;

  /// The id is the key's, so one from the caller does not count.
  @override
  Future<({String id, JsonMap? space})> draft(String? given) async {
    final (:sharing, sync: _) = await _engine();
    final space = await sharing.draft();
    return (id: space['id'] as String, space: space);
  }

  Future<bool> _announced(String id) async {
    final space = await Stores.spaces.record(id).get(await _ledger.db);
    return space != null && space['change'] == null;
  }

  @override
  Future<void> delete(String id) async {
    await checkSettled(await _ledger.db, id);
    if (await _announced(id)) await _api.delete('/sealed/$id');
    await (await _engine()).sync.drop(id);
  }

  @override
  Future<void> removeMember(String id, String userId) async {
    final db = await _ledger.db;
    await checkRemoval(db, id, userId);
    final (:sharing, :sync) = await _engine();
    final me = (await _ledger.me(db)).id;
    final seated = await sharing.seated(id);
    if (userId != me) {
      // The key first: from then on they cannot read anything new.
      if (seated.contains(userId)) {
        await sharing.seat(id, remove: {userId});
        await _api.delete('/sealed/$id/members/$userId');
      }
      return super.removeMember(id, userId);
    }
    if (seated.length < 2) {
      throw const ApiError.conflict(
        'Nobody else can open this group. Archive it to put it away, or '
        'delete it once everyone is settled up.',
      );
    }
    // The others learn of it while this device can still write to the group.
    await super.removeMember(id, me);
    await sync.run();
    await sharing.leave(id);
    await _api.delete('/sealed/$id/members/$me');
    await sync.drop(id);
  }
}
