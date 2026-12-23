import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/mode.dart';
import 'package:fairshare/features/admin/data/remote_admin_repository.dart';
import 'package:fairshare/features/admin/domain/admin.dart';

/// Administration exists only on a server.
final adminRepositoryProvider = Provider<AdminRepository>(
  (ref) => byMode(
    ref,
    remote: RemoteAdminRepository.new,
    sealed: RemoteAdminRepository.new,
  ),
);
