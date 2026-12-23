import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/ledger.dart';
import 'package:fairshare/features/friends/data/providers.dart';
import 'package:fairshare/features/friends/domain/friend.dart';

final friendsProvider = FutureProvider<List<Friend>>((ref) {
  ref.watch(ledgerVersionProvider);
  return ref.watch(friendsRepositoryProvider).list();
});

final friendDetailProvider = FutureProvider.family<FriendDetail, String>((
  ref,
  id,
) {
  ref.watch(ledgerVersionProvider);
  return ref.watch(friendsRepositoryProvider).get(id);
});
