import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/routes.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/features/auth/presentation/auth_layout.dart';
import 'package:splitspends/features/encryption/data/providers.dart';
import 'package:splitspends/features/encryption/presentation/own_code.dart';
import 'package:splitspends/features/encryption/presentation/secret_field.dart';
import 'package:splitspends/features/invites/presentation/join_state.dart';
import 'package:splitspends/features/invites/presentation/providers.dart';

/// Opens the invite link of an encrypted group. The server does not know the
/// group's name, so there is nothing to preview.
class EncryptedJoin extends ConsumerStatefulWidget {
  const EncryptedJoin({
    super.key,
    required this.token,
    required this.manager,
    required this.code,
    required this.server,
    required this.state,
    required this.onSignIn,
  });

  final String token;
  final String manager;
  final String code;
  final String server;
  final JoinState state;
  final VoidCallback onSignIn;

  @override
  ConsumerState<EncryptedJoin> createState() => _EncryptedJoinState();
}

class _EncryptedJoinState extends ConsumerState<EncryptedJoin> {
  bool _busy = false;
  String? _error;

  /// Whom the person asked.
  String? _asked;

  Future<void> _ask() async {
    final container = ProviderScope.containerOf(context, listen: false);
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final groups = await container.read(encryptedGroupsProvider.future);
      final name = await groups.join(widget.token, widget.manager, widget.code);
      container.read(pendingInviteProvider.notifier).set(null);
      if (mounted) setState(() => _asked = name);
      await container.read(sealedSyncProvider.notifier).sync();
    } catch (error) {
      if (mounted) setState(() => _error = describeError(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    if (_asked case final name?) {
      return AuthLayout(
        title: 'Almost there',
        subtitle: '$name can let you in now.',
        children: [
          OwnCode(
            'Read this code to $name, in person or on a call. They compare it '
            'in the settings of the group. The group then appears in your '
            'list.',
          ),
          const SizedBox(height: 24),
          FilledButton(
            key: const Key('join-done'),
            onPressed: () => context.go(Routes.groups),
            child: const Text('Done'),
          ),
        ],
      );
    }
    final encrypted = ref.watch(appModeProvider) == AppMode.encrypted;
    final host = Uri.tryParse(widget.server)?.host ?? widget.server;
    final (String note, Widget action) = switch (widget.state) {
      JoinState.join when encrypted => (
        'Someone in the group compares a code with you before you get in.',
        FilledButton(
          key: const Key('join-ask'),
          onPressed: _busy ? null : _ask,
          child: _busy ? const ButtonSpinner() : const Text('Ask to join'),
        ),
      ),
      JoinState.join => (
        'To join, turn on encryption for your account first. Then open this '
            'link again.',
        FilledButton(
          key: const Key('join-encrypt'),
          onPressed: () => context.go(Routes.encryption),
          child: const Text('About encryption'),
        ),
      ),
      JoinState.otherServer => (
        'This invite is for $host, but you are signed in to another server. '
            'Sign out first to join with an account on $host.',
        OutlinedButton(
          onPressed: () => context.go(Routes.home),
          child: const Text('Open Split Spends'),
        ),
      ),
      JoinState.onDevice => (
        'Invite links need a Split Spends server, and you use Split Spends on '
            'this device only.',
        FilledButton(
          key: const Key('join-connect'),
          onPressed: widget.onSignIn,
          child: const Text('Connect to this server'),
        ),
      ),
      JoinState.signIn => (
        'Sign in with your email first. New to this server? The invite lets '
            'you create an account.',
        FilledButton(
          key: const Key('join-sign-in'),
          onPressed: widget.onSignIn,
          child: const Text('Sign in'),
        ),
      ),
    };
    return AuthLayout(
      showBack: true,
      title: 'Join an encrypted group',
      subtitle:
          'Only its members can read it. The server does not know its name.',
      children: [
        Text(note),
        if (_error != null) ...[
          const SizedBox(height: 16),
          Text(
            _error!,
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
        ],
        const SizedBox(height: 24),
        action,
      ],
    );
  }
}
