import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:fairshare/core/api/api_error.dart';
import 'package:fairshare/core/auth/session.dart';
import 'package:fairshare/core/sealed/providers.dart';
import 'package:fairshare/core/widgets/states.dart';
import 'package:fairshare/features/encryption/data/encryption_switch.dart';
import 'package:fairshare/features/encryption/data/providers.dart';
import 'package:fairshare/features/encryption/presentation/own_code.dart';
import 'package:fairshare/features/encryption/presentation/secret_field.dart';
import 'package:fairshare/features/encryption/presentation/sign_in_again.dart';
import 'package:fairshare/features/encryption/presentation/turn_on_screen.dart';
import 'package:fairshare/features/encryption/presentation/unlock_screen.dart';

/// End-to-end encryption of the account: what it means, turning it on and
/// off, and its keys.
class EncryptionScreen extends ConsumerWidget {
  const EncryptionScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final on = ref.watch(appModeProvider) == AppMode.encrypted;
    return Scaffold(
      appBar: AppBar(title: const Text('End-to-end encryption')),
      body: ListView(
        padding: const EdgeInsets.only(top: 8, bottom: 48),
        children: [MaxWidth(child: on ? const _On() : const _Off())],
      ),
    );
  }
}

class _Point extends StatelessWidget {
  const _Point(this.icon, this.text);

  final IconData icon;
  final String text;

  @override
  Widget build(BuildContext context) =>
      ListTile(leading: Icon(icon), title: Text(text));
}

class _Off extends ConsumerWidget {
  const _Off();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final status = ref.watch(encryptionStatusProvider);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const _Point(
          Icons.lock_rounded,
          'Expenses, groups, comments and receipts are encrypted on your '
          'devices. Whoever runs the server cannot read them.',
        ),
        const _Point(
          Icons.key_rounded,
          'You choose a passphrase and get a recovery key. If you lose both, '
          'your expenses are gone.',
        ),
        const _Point(
          Icons.groups_rounded,
          'You can share groups with people who turned encryption on too. '
          'The people in your groups today stay as names.',
        ),
        const _Point(
          Icons.do_not_disturb_on_outlined,
          'Emails, push notifications, reminders, API tokens and receipt '
          'scanning stop, because they need a server that can read.',
        ),
        const SizedBox(height: 8),
        ...switch (status) {
          AsyncValue(:final value?) when value.vault => [const _Interrupted()],
          AsyncValue(:final value?) => [_TurnOn(status: value)],
          AsyncValue(:final error?) => [
            InlineError(
              error: error,
              onRetry: () => ref.invalidate(encryptionStatusProvider),
            ),
          ],
          _ => const [LinearProgressIndicator()],
        },
      ],
    );
  }
}

class _TurnOn extends ConsumerWidget {
  const _TurnOn({required this.status});

  final EncryptionStatus status;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final shared = status.blockers;
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (shared.isNotEmpty) ...[
            Text(
              'You share a group or an open balance with '
              '${_names(shared)}, who could no longer see it. Settle up and '
              'leave those groups first.',
              key: const Key('encryption-blocked'),
            ),
            const SizedBox(height: 16),
          ],
          FilledButton.icon(
            key: const Key('turn-on'),
            onPressed: shared.isNotEmpty
                ? null
                : () => Navigator.of(context, rootNavigator: true).push(
                    MaterialPageRoute<void>(
                      fullscreenDialog: true,
                      builder: (_) => const TurnOnScreen(),
                    ),
                  ),
            icon: const Icon(Icons.lock_rounded),
            label: const Text('Turn on'),
          ),
        ],
      ),
    );
  }

  static String _names(List<String> names) => names.length > 3
      ? '${names.take(3).join(', ')} and ${names.length - 3} more'
      : names.join(', ');
}

/// The keys exist, but the account was never switched.
class _Interrupted extends ConsumerWidget {
  const _Interrupted();

  Future<void> _continue(BuildContext context, WidgetRef ref) async {
    final encryption = ref.read(encryptionProvider);
    final done = await askPassphrase(
      context,
      title: 'Finish turning on',
      message: 'Enter the passphrase you chose.',
      action: 'Encrypt',
      run: (passphrase) => encryption.turnOn(passphrase: passphrase),
    );
    if (done && context.mounted) {
      showMessage(context, 'Your account is encrypted');
    }
  }

  Future<void> _discard(BuildContext context, WidgetRef ref) async {
    final encryption = ref.read(encryptionProvider);
    await askPassphrase(
      context,
      title: 'Start over',
      message:
          'This deletes the unfinished encryption keys. Your expenses stay as '
          'they are. Enter the passphrase you chose.',
      action: 'Delete keys',
      run: encryption.discard,
    );
    ref.invalidate(encryptionStatusProvider);
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 16),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const Text(
          'Switching was interrupted. Your expenses are still readable by the '
          'server.',
        ),
        const SizedBox(height: 16),
        FilledButton(
          key: const Key('encryption-continue'),
          onPressed: () => _continue(context, ref),
          child: const Text('Finish turning on'),
        ),
        const SizedBox(height: 8),
        TextButton(
          onPressed: () => _discard(context, ref),
          child: const Text('Start over'),
        ),
      ],
    ),
  );
}

class _On extends ConsumerWidget {
  const _On();

  Future<void> _changePassphrase(BuildContext context, WidgetRef ref) async {
    final encryption = ref.read(encryptionProvider);
    final done = await askPassphrase(
      context,
      title: 'Change passphrase',
      message: 'Your other devices stay unlocked.',
      action: 'Change',
      isNew: true,
      run: (passphrase) => encryption.change(passphrase: passphrase),
    );
    if (done && context.mounted) showMessage(context, 'Passphrase changed');
  }

  Future<void> _renewRecovery(BuildContext context, WidgetRef ref) async {
    final encryption = ref.read(encryptionProvider);
    final ok = await confirm(
      context,
      title: 'Make a new recovery key?',
      message: 'The one you have stops working.',
      action: 'Make new key',
    );
    if (!ok || !context.mounted) return;
    String? key;
    final made = await runChange(context, (_) async {
      key = await encryption.change(renewRecovery: true);
    });
    if (!made || !context.mounted) return;
    await showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (context) => AlertDialog(
        title: const Text('Your new recovery key'),
        content: SizedBox(
          width: 380,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              const Text('Keep it somewhere safe. It is shown only now.'),
              const SizedBox(height: 16),
              CodeBlock(key!, copied: 'Recovery key copied'),
            ],
          ),
        ),
        actions: [
          FilledButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('I kept it'),
          ),
        ],
      ),
    );
  }

  Future<void> _lock(BuildContext context, WidgetRef ref) async {
    final account = ref.read(sealedAccountProvider);
    final waiting = await account.waiting();
    if (!context.mounted) return;
    final ok = await confirm(
      context,
      title: 'Lock this device?',
      message: waiting > 0
          ? 'Changes that have not reached the server yet are lost: $waiting. '
                'You need the passphrase to open your account again.'
          : 'You need the passphrase to open your account again.',
      action: 'Lock',
    );
    if (!ok || !context.mounted) return;
    await runChange(context, (_) => account.lock());
  }

  Future<void> _turnOff(BuildContext context, WidgetRef ref) async {
    final encryption = ref.read(encryptionProvider);
    final ok = await confirm(
      context,
      title: 'Turn encryption off?',
      message:
          'Everything goes back to the server in readable form, and whoever '
          'runs it can read it. Deleted expenses do not come back.',
      action: 'Turn off',
      actionKey: const Key('turn-off-confirm'),
    );
    if (!ok || !context.mounted) return;
    showMessage(context, 'Turning encryption off. Keep the app open.');
    await runChange(context, (_) async {
      await withRecentSignIn(context, encryption.turnOff);
    });
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final scheme = Theme.of(context).colorScheme;
    final error = ref.watch(sealedSyncProvider).error;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const _Point(
          Icons.lock_rounded,
          'Your expenses, groups, comments and receipts are encrypted. Only '
          'your devices and the members of a group can read them. The server '
          'still sees your name and email, who shares a group, and when '
          'something changes.',
        ),
        if (error != null) _Problem(error: error),
        const SectionHeader('Your code'),
        const Padding(
          padding: EdgeInsets.symmetric(horizontal: 20),
          child: OwnCode(
            'People who share a group with you compare this code, to be sure '
            'that the server did not hand them a false key.',
          ),
        ),
        const SectionHeader('Keys'),
        ListTile(
          key: const Key('change-passphrase'),
          leading: const Icon(Icons.password_rounded),
          title: const Text('Change passphrase'),
          onTap: () => _changePassphrase(context, ref),
        ),
        ListTile(
          leading: const Icon(Icons.key_rounded),
          title: const Text('New recovery key'),
          subtitle: const Text('If you lost yours, or someone else saw it'),
          onTap: () => _renewRecovery(context, ref),
        ),
        ListTile(
          key: const Key('lock'),
          leading: const Icon(Icons.lock_clock_outlined),
          title: const Text('Lock this device'),
          subtitle: const Text('Deletes the key and the copy kept here'),
          onTap: () => _lock(context, ref),
        ),
        ListTile(
          key: const Key('turn-off'),
          leading: Icon(Icons.lock_open_rounded, color: scheme.error),
          title: Text(
            'Turn encryption off',
            style: TextStyle(color: scheme.error),
          ),
          subtitle: const Text(
            'Possible once nobody else is in your encrypted groups',
          ),
          onTap: () => _turnOff(context, ref),
        ),
      ],
    );
  }
}

/// Why the account does not sync.
class _Problem extends ConsumerWidget {
  const _Problem({required this.error});

  final ApiError error;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final scheme = Theme.of(context).colorScheme;
    return Card(
      color: scheme.errorContainer,
      margin: const EdgeInsets.fromLTRB(16, 8, 16, 0),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              describeError(error),
              style: TextStyle(color: scheme.onErrorContainer),
            ),
            const SizedBox(height: 8),
            Wrap(
              spacing: 8,
              children: [
                TextButton(
                  onPressed: ref.read(sealedSyncProvider.notifier).sync,
                  child: const Text('Try again'),
                ),
                if (const {
                  'VAULT_Ended',
                  'VAULT_Unproven',
                }.contains(error.code))
                  TextButton(
                    onPressed: () => leaveEncryption(
                      context,
                      isSigned: error.code == 'VAULT_Ended',
                    ),
                    child: const Text('Encryption was turned off'),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
