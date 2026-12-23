import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/ledger.dart';
import 'package:fairshare/core/api/api_client.dart';
import 'package:fairshare/core/paging/paged.dart';
import 'package:fairshare/features/activity/data/providers.dart';
import 'package:fairshare/features/activity/domain/activity.dart';

/// Activity feed; the argument is a group id or `''` for everything.
final activityFeedProvider =
    AsyncNotifierProvider.family<ActivityFeed, Paged<Activity>, String>(
      ActivityFeed.new,
    );

class ActivityFeed extends PagedNotifier<Activity> {
  ActivityFeed(this.groupId);

  final String groupId;

  @override
  Future<PageResult<Activity>> fetch(int offset, int limit) => ref
      .read(activityRepositoryProvider)
      .list(
        groupId: groupId.isEmpty ? null : groupId,
        limit: limit,
        offset: offset,
      );

  @override
  Object key(Activity item) => item.id;

  @override
  Future<Paged<Activity>> build() {
    ref
      ..watch(ledgerVersionProvider)
      ..watch(activityRepositoryProvider);
    return super.build();
  }
}
