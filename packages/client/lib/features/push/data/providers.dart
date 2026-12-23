import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/mode.dart';
import 'package:fairshare/features/push/data/remote_push_repository.dart';
import 'package:fairshare/features/push/domain/push_repository.dart';

/// Push devices exist only on a server.
final pushRepositoryProvider = Provider<PushRepository>(
  (ref) => byMode(ref, remote: RemotePushRepository.new),
);
