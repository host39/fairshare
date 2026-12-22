import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/sealed/providers.dart';

/// Pull to refresh. An encrypted account syncs first, since its screens only
/// read what is on the device.
class PullToRefresh extends ConsumerWidget {
  const PullToRefresh({
    super.key,
    required this.onRefresh,
    required this.child,
  });

  final Future<void> Function() onRefresh;
  final Widget child;

  @override
  Widget build(BuildContext context, WidgetRef ref) => RefreshIndicator(
    onRefresh: () async {
      if (ref.read(appModeProvider) == AppMode.encrypted) {
        await ref.read(sealedSyncProvider.notifier).sync();
      }
      if (context.mounted) await onRefresh();
    },
    child: child,
  );
}
