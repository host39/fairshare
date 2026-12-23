import 'package:fairshare/core/api/api_client.dart';
import 'package:fairshare/features/friends/domain/friends_repository.dart';
import 'package:fairshare/features/friends/domain/friend.dart';

/// HTTP implementation used in connected mode.
class RemoteFriendsRepository implements FriendsRepository {
  RemoteFriendsRepository(this._api);

  final ApiClient _api;

  @override
  Future<List<Friend>> list() async =>
      (await _api.getList('/friends', Friend.fromJson)).items;

  @override
  Future<Friend> add({String? email, String? name}) =>
      _api.postData('/friends', {
        if (email != null && email.isNotEmpty) 'email': email,
        if (name != null && name.isNotEmpty) 'name': name,
      }, (d) => Friend.fromJson(d as JsonMap));

  @override
  Future<Friend> invite(String userId, String email) => _api.patchData(
    '/friends/$userId',
    {'email': email},
    (d) => Friend.fromJson(d as JsonMap),
  );

  @override
  Future<FriendDetail> get(String userId) => _api.getData(
    '/friends/$userId',
    (d) => FriendDetail.fromJson(d as JsonMap),
  );

  @override
  Future<void> remove(String userId) => _api.delete('/friends/$userId');
}
