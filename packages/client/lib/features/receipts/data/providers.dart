import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/mode.dart';
import 'package:fairshare/core/sealed/providers.dart';
import 'package:fairshare/features/receipts/data/local_receipts_repository.dart';
import 'package:fairshare/features/receipts/data/remote_receipts_repository.dart';
import 'package:fairshare/features/receipts/data/sealed_receipts_repository.dart';
import 'package:fairshare/features/receipts/domain/receipts_repository.dart';

/// Receipts and AI need a server (AI is a server-side feature).
final receiptsRepositoryProvider = Provider<ReceiptsRepository>(
  (ref) => byMode(
    ref,
    remote: RemoteReceiptsRepository.new,
    local: () => const LocalReceiptsRepository(),
    sealed: (_) => SealedReceiptsRepository(
      ref.watch(localLedgerProvider),
      () => ref.read(sealedEngineProvider.future),
    ),
  ),
);
