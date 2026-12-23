import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/mode.dart';
import 'package:fairshare/features/friends/data/local_friends_repository.dart';
import 'package:fairshare/features/friends/data/remote_friends_repository.dart';
import 'package:fairshare/features/friends/domain/friends_repository.dart';

final friendsRepositoryProvider = Provider<FriendsRepository>(
  (ref) => byMode(
    ref,
    remote: RemoteFriendsRepository.new,
    local: () => LocalFriendsRepository(ref.watch(localLedgerProvider)),
  ),
);
