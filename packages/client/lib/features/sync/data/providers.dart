import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/auth/session.dart';
import 'package:fairshare/core/mode.dart';
import 'package:fairshare/features/sync/data/backup_service.dart';
import 'package:fairshare/features/sync/data/import_service.dart';

/// Uploads on-device data to an account.
final importServiceProvider = Provider<ImportService>(
  (ref) => ImportService(
    ref.watch(deviceLedgerProvider),
    ref.read(httpClientProvider),
  ),
);

final backupServiceProvider = Provider<BackupService>(
  (ref) => BackupService(ref.watch(deviceLedgerProvider)),
);
