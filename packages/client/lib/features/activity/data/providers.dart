import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/mode.dart';
import 'package:fairshare/features/activity/data/local_activity_repository.dart';
import 'package:fairshare/features/activity/data/remote_activity_repository.dart';
import 'package:fairshare/features/activity/domain/activity_repository.dart';

final activityRepositoryProvider = Provider<ActivityRepository>(
  (ref) => byMode(
    ref,
    remote: RemoteActivityRepository.new,
    local: () => LocalActivityRepository(ref.watch(localLedgerProvider)),
  ),
);
