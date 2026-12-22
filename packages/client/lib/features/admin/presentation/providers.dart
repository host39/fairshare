import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:splitspends/features/admin/data/providers.dart';
import 'package:splitspends/features/admin/domain/admin.dart';

final signupSettingsProvider = FutureProvider.autoDispose<SignupSettings>(
  (ref) => ref.watch(adminRepositoryProvider).signup(),
);

final signupRequestsProvider = FutureProvider.autoDispose
    .family<List<SignupRequest>, String>(
      (ref, status) =>
          ref.watch(adminRepositoryProvider).requests(status: status),
    );

final accountsProvider = FutureProvider.autoDispose<List<Account>>(
  (ref) => ref.watch(adminRepositoryProvider).accounts(),
);
