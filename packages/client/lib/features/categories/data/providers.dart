import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/mode.dart';
import 'package:fairshare/features/categories/data/local_categories_repository.dart';
import 'package:fairshare/features/categories/data/remote_categories_repository.dart';
import 'package:fairshare/features/categories/domain/categories_repository.dart';

final categoriesRepositoryProvider = Provider<CategoriesRepository>(
  (ref) => byMode(
    ref,
    remote: RemoteCategoriesRepository.new,
    local: () => LocalCategoriesRepository(ref.watch(localLedgerProvider)),
  ),
);
