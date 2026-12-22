import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/sealed/sync.dart';
import 'package:splitspends/core/widgets/states.dart';
import 'package:splitspends/features/encryption/data/providers.dart';
import 'package:splitspends/features/encryption/presentation/compare_dialog.dart';
import 'package:splitspends/features/encryption/presentation/own_code.dart';

/// Encrypted groups the person asked to join and cannot read yet.
class JoiningGroups extends ConsumerWidget {
  const JoiningGroups({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    if (ref.watch(appModeProvider) != AppMode.encrypted) {
      return const SizedBox.shrink();
    }
    return Column(
      children: [
        for (final group in ref.watch(sealedSyncProvider).joining)
          _Joining(key: ValueKey(group.space), group: group),
      ],
    );
  }
}

class _Joining extends StatelessWidget {
  const _Joining({super.key, required this.group});

  final Joining group;

  Future<void> _withdraw(BuildContext context) async {
    final ok = await confirm(
      context,
      title: 'Stop waiting?',
      message: 'You can open the link again later.',
      action: 'Stop waiting',
    );
    if (!ok || !context.mounted) return;
    await runChange(context, (container) async {
      final groups = await container.read(encryptedGroupsProvider.future);
      await groups.withdraw(group.space);
      await container.read(sealedSyncProvider.notifier).sync();
    });
  }

  Future<void> _compare(BuildContext context, String manager) =>
      runChange(context, (container) async {
        final groups = await container.read(encryptedGroupsProvider.future);
        final person = await groups.member(group.space, manager);
        final key = await groups.key(manager);
        if (!context.mounted) return;
        final answer = await compareCode(
          context,
          person: person,
          key: key,
          accept: 'It matches',
          refuse: 'Refuse group',
        );
        if (answer == null) return;
        await (answer.same ? groups.trust(key) : groups.withdraw(group.space));
        await container.read(sealedSyncProvider.notifier).sync();
      });

  @override
  Widget build(BuildContext context) {
    final manager = group.manager;
    return Card(
      margin: const EdgeInsets.fromLTRB(16, 8, 16, 8),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              manager == null
                  ? 'Waiting to join an encrypted group'
                  : 'Check who shares a group with you',
              style: Theme.of(context).textTheme.titleMedium,
            ),
            const SizedBox(height: 8),
            manager == null
                ? const OwnCode(
                    'Read this code to a member. They compare it and let you '
                    'in from the settings of the group.',
                  )
                : const Text(
                    'You have not compared codes with the person who changed '
                    'this group last. Until then it stays closed.',
                  ),
            const SizedBox(height: 8),
            Align(
              alignment: Alignment.centerRight,
              child: manager == null
                  ? TextButton(
                      onPressed: () => _withdraw(context),
                      child: const Text('Stop waiting'),
                    )
                  : FilledButton.tonal(
                      onPressed: () => _compare(context, manager),
                      child: const Text('Compare codes'),
                    ),
            ),
          ],
        ),
      ),
    );
  }
}
