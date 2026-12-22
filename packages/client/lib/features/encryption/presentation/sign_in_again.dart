import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/features/auth/data/providers.dart';
import 'package:splitspends/features/auth/presentation/otp_input.dart';

/// Runs [action]. When the server wants a fresh sign-in for it, asks for a
/// code from the person's email and runs it again. False when they cancel.
Future<bool> withRecentSignIn(
  BuildContext context,
  Future<void> Function() action,
) async {
  try {
    await action();
    return true;
  } on ApiError catch (error) {
    if (!error.needsRecentSignIn) rethrow;
  }
  if (!context.mounted) return false;
  final again = await showDialog<bool>(
    context: context,
    barrierDismissible: false,
    builder: (context) => const _SignInAgain(),
  );
  if (again != true) return false;
  await action();
  return true;
}

class _SignInAgain extends ConsumerStatefulWidget {
  const _SignInAgain();

  @override
  ConsumerState<_SignInAgain> createState() => _SignInAgainState();
}

class _SignInAgainState extends ConsumerState<_SignInAgain> {
  final _code = TextEditingController();
  bool _sent = false;
  bool _busy = false;
  String? _error;

  Session get _session => ref.read(sessionProvider).requireValue;

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  Future<void> _run(Future<void> Function() action) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action();
    } catch (error) {
      _code.clear();
      if (mounted) setState(() => _error = describeError(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _send() => _run(() async {
    final session = _session;
    await ref
        .read(authRepositoryProvider)
        .requestCode(session.serverUrl, session.me!.email!);
    if (mounted) setState(() => _sent = true);
  });

  Future<void> _verify(String code) => _run(() async {
    final session = _session;
    final signedIn = await ref
        .read(authRepositoryProvider)
        .verifyCode(session.serverUrl, session.me!.email!, code);
    await ref.read(sessionProvider.notifier).renew(signedIn.token);
    if (mounted) Navigator.pop(context, true);
  });

  @override
  Widget build(BuildContext context) {
    final email = ref.watch(meProvider)?.email ?? '';
    return AlertDialog(
      title: const Text('Confirm that it is you'),
      content: SizedBox(
        width: 380,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              _sent
                  ? 'Enter the code sent to $email.'
                  : 'You signed in a while ago. Get a code at $email to go on.',
            ),
            if (_sent) ...[
              const SizedBox(height: 16),
              OtpInput(
                controller: _code,
                enabled: !_busy,
                onCompleted: _verify,
              ),
            ],
            if (_error != null) ...[
              const SizedBox(height: 12),
              Text(
                _error!,
                style: TextStyle(color: Theme.of(context).colorScheme.error),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context, false),
          child: const Text('Cancel'),
        ),
        if (!_sent)
          FilledButton(
            key: const Key('send-code'),
            onPressed: _busy ? null : _send,
            child: const Text('Send code'),
          ),
      ],
    );
  }
}
