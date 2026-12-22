import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';

/// Picks the repository implementation for the current mode. Each feature
/// declares its repository providers with this in its data/providers.dart,
/// so screens and providers depend on the domain interfaces only.
///
/// An encrypted account uses [local] with its own ledger: the server cannot
/// read its records, so every rule runs on the device. [sealed] replaces it
/// where the server is still involved.
T byMode<T>(
  Ref ref, {
  required T Function(ApiClient api) remote,
  T Function()? local,
  T Function(ApiClient api)? sealed,
}) {
  switch (ref.watch(appModeProvider)) {
    case AppMode.encrypted when sealed != null:
      return sealed(ref.watch(apiClientProvider));
    case AppMode.connected:
      return remote(ref.watch(apiClientProvider));
    case AppMode.local || AppMode.encrypted || AppMode.unset:
      if (local != null) return local();
      throw const ApiError.needsServer(
        'This works only when connected to a server.',
      );
  }
}

/// The ledger of local mode, which stays on the device after signing in.
final deviceLedgerProvider = Provider<LocalLedger>(
  (ref) => LocalLedger(() => ref.read(databaseProvider.future)),
);

/// The ledger behind every local implementation: the device's, or the
/// signed-in account's when it is encrypted.
final localLedgerProvider = Provider<LocalLedger>(
  (ref) => ref.watch(appModeProvider) == AppMode.encrypted
      ? LocalLedger(() => ref.read(sealedDatabaseProvider.future), sealed: true)
      : ref.watch(deviceLedgerProvider),
);

/// Creates due recurring expenses on start in on-device mode (the server
/// does this itself in connected mode, and syncing for encrypted accounts). Yields how many were created.
final localMaintenanceProvider = FutureProvider<int>((ref) async {
  if (ref.watch(appModeProvider) != AppMode.local) return 0;
  return ref.watch(localLedgerProvider).runRecurring();
});
