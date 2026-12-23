import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:fairshare/app/router.dart';
import 'package:fairshare/core/theme/theme.dart';
import 'package:fairshare/core/theme/settings.dart';
import 'package:fairshare/features/push/presentation/providers.dart';

class FairshareApp extends ConsumerWidget {
  const FairshareApp({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    ref.watch(pushSignOutProvider);
    return MaterialApp.router(
      title: 'Fairshare',
      locale: const Locale('en', 'US'),
      supportedLocales: const [Locale('en', 'US')],
      debugShowCheckedModeBanner: false,
      theme: AppTheme.light(ref.watch(themeColorProvider)),
      darkTheme: AppTheme.dark(ref.watch(themeColorProvider)),
      themeMode: ref.watch(themeModeProvider),
      routerConfig: ref.watch(routerProvider),
    );
  }
}
