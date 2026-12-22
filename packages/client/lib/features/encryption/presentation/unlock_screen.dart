import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/sealed/providers.dart';
import 'package:splitspends/core/widgets/states.dart';
import 'package:splitspends/features/account/presentation/sign_out.dart';
import 'package:splitspends/features/auth/presentation/auth_layout.dart';
import 'package:splitspends/features/encryption/presentation/secret_field.dart';

/// Opens an encrypted account on this device. The router leads here while it
/// is locked, and on once it is not.
class UnlockScreen extends ConsumerStatefulWidget {
  const UnlockScreen({super.key});

  @override
  ConsumerState<UnlockScreen> createState() => _UnlockScreenState();
}

class _UnlockScreenState extends ConsumerState<UnlockScreen> {
  final _secret = TextEditingController();
  bool _recovery = false;
  bool _busy = false;

  /// The server says there is no key, although this device knows of one.
  bool _missing = false;
  String? _error;

  @override
  void dispose() {
    _secret.dispose();
    super.dispose();
  }

  Future<void> _unlock() async {
    if (_busy || _secret.text.isEmpty) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      final account = ref.read(sealedAccountProvider);
      await (_recovery
          ? account.unlock(recovery: _secret.text)
          : account.unlock(passphrase: _secret.text));
    } catch (error) {
      if (mounted) {
        setState(() {
          _error = describeError(error);
          _missing = error is ApiError && error.status == 404;
        });
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) => AuthLayout(
    title: 'Unlock your account',
    subtitle: _recovery
        ? 'Enter the recovery key you kept when you turned encryption on.'
        : 'Your expenses are encrypted. Enter your passphrase to read them on '
              'this device.',
    children: [
      SecretField(
        key: const Key('unlock-secret'),
        controller: _secret,
        autofocus: true,
        label: _recovery ? 'Recovery key' : 'Passphrase',
        error: _error,
        onSubmitted: _unlock,
      ),
      const SizedBox(height: 20),
      FilledButton(
        key: const Key('unlock'),
        onPressed: _busy ? null : _unlock,
        child: _busy ? const ButtonSpinner() : const Text('Unlock'),
      ),
      const SizedBox(height: 8),
      TextButton(
        key: const Key('unlock-other'),
        onPressed: _busy
            ? null
            : () => setState(() {
                _recovery = !_recovery;
                _error = null;
                _secret.clear();
              }),
        child: Text(_recovery ? 'Use the passphrase' : 'Use the recovery key'),
      ),
      if (_missing)
        TextButton(
          onPressed: () => leaveEncryption(context),
          child: const Text('Encryption was turned off'),
        ),
      TextButton(
        onPressed: () => signOut(context, ref),
        child: const Text('Sign out'),
      ),
    ],
  );
}

/// The server says that the account is not encrypted, without proof. Only
/// the person knows whether they turned it off on another device.
Future<void> leaveEncryption(BuildContext context) async {
  final ok = await confirm(
    context,
    title: 'Did you turn encryption off?',
    message:
        'The server says that this account is no longer encrypted, and this '
        'device cannot check that. Continue only if you turned encryption off '
        'on another device. From then on, whoever runs the server can read '
        'what you add, and the encrypted copy on this device is deleted.',
    action: 'I turned it off',
  );
  if (!ok || !context.mounted) return;
  await runChange(
    context,
    (container) =>
        container.read(sealedAccountProvider).forget(encrypted: false),
  );
}
