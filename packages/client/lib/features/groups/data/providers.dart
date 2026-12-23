import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/auth/session.dart';
import 'package:fairshare/core/mode.dart';
import 'package:fairshare/core/sealed/providers.dart';
import 'package:fairshare/core/sync/outbox_sync.dart';
import 'package:fairshare/features/groups/data/local_groups_repository.dart';
import 'package:fairshare/features/groups/data/offline_groups_repository.dart';
import 'package:fairshare/features/groups/data/remote_groups_repository.dart';
import 'package:fairshare/features/groups/data/sealed_groups_repository.dart';
import 'package:fairshare/features/groups/domain/groups_repository.dart';

final groupsRepositoryProvider = Provider<GroupsRepository>(
  (ref) => byMode(
    ref,
    remote: (api) => OfflineGroupsRepository(
      RemoteGroupsRepository(api),
      ref.watch(outboxProvider),
      me: () => ref.read(meProvider),
    ),
    local: () => LocalGroupsRepository(ref.watch(localLedgerProvider)),
    sealed: (api) => SealedGroupsRepository(
      ref.watch(localLedgerProvider),
      api,
      () async => (
        sharing: await ref.read(sharingProvider.future),
        sync: await ref.read(sealedEngineProvider.future),
      ),
    ),
  ),
);
