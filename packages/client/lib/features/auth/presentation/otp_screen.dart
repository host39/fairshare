import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/routes.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/features/auth/data/providers.dart';
import 'package:splitspends/features/sync/data/providers.dart';
import 'package:splitspends/features/auth/domain/auth_repository.dart';
import 'package:splitspends/features/auth/presentation/auth_layout.dart';
import 'package:splitspends/features/auth/presentation/otp_input.dart';
import 'package:splitspends/features/invites/presentation/providers.dart';

/// Where someone is between their email address and the app.
enum _Step { code, link, setup, joining, waiting, declined, refused, name }

/// Step 2: enter the emailed code, or open the emailed link; step 3 (new
/// accounts): your name. The first person on a new server can become its
/// administrator in between.
class OtpScreen extends ConsumerStatefulWidget {
  const OtpScreen({super.key, required this.email}) : link = null;

  /// Opened from the link in the email.
  const OtpScreen.link({super.key, required String this.link}) : email = '';

  final String email;
  final String? link;

  @override
  ConsumerState<OtpScreen> createState() => _OtpScreenState();
}

class _OtpScreenState extends ConsumerState<OtpScreen> {
  static const _resendSeconds = 30;

  final _code = TextEditingController();
  final _name = TextEditingController();
  final _setup = TextEditingController();
  Timer? _timer;
  int _cooldown = _resendSeconds;
  bool _busy = false;
  bool _resending = false;
  String? _error;
  late _Step _step = widget.link == null ? _Step.code : _Step.link;

  /// The proven email address, before the person has joined.
  SignIn? _signedIn;
  LoginResult? _login;

  String get _server => ref.read(sessionProvider).value?.serverUrl ?? '';
  AuthRepository get _auth => ref.read(authRepositoryProvider);

  @override
  void initState() {
    super.initState();
    if (widget.link == null) _startCooldown();
  }

  @override
  void dispose() {
    _timer?.cancel();
    _code.dispose();
    _name.dispose();
    _setup.dispose();
    super.dispose();
  }

  void _startCooldown() {
    _timer?.cancel();
    setState(() => _cooldown = _resendSeconds);
    _timer = Timer.periodic(const Duration(seconds: 1), (timer) {
      if (!mounted) return;
      setState(() => _cooldown--);
      if (_cooldown <= 0) timer.cancel();
    });
  }

  /// Runs one step at a time and shows what went wrong.
  Future<void> _run(Future<void> Function() action) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action();
    } catch (error) {
      if (!mounted) return;
      _code.clear();
      setState(() => _error = describeError(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _verify(String code) => _run(() async {
    _signedIn = await _auth.verifyCode(_server, widget.email, code);
    await _enter();
  });

  Future<void> _openLink() => _run(() async {
    _signedIn = await _auth.verifyLink(_server, widget.link!);
    await _enter();
  });

  /// The code is used up from here on, so a failure offers this step again.
  Future<void> _enter() async {
    if (!mounted) return;
    setState(() => _step = _Step.joining);
    if (await _auth.needsSetup(_server)) {
      if (mounted) setState(() => _step = _Step.setup);
      return;
    }
    await _join();
  }

  Future<void> _becomeAdministrator() => _run(() async {
    final token = _setup.text.trim();
    if (token.isEmpty) {
      setState(() => _error = 'Enter the setup token.');
      return;
    }
    await _auth.setUp(_server, _signedIn!.token, token);
    await _join();
  });

  Future<void> _join() async {
    if (!mounted) return;
    setState(() => _step = _Step.joining);
    final signedIn = _signedIn!;
    final Admission admission;
    try {
      admission = await _auth.join(
        _server,
        signedIn.token,
        invite: ref.read(pendingInviteProvider)?.token,
      );
    } on ApiError catch (error) {
      if (error.code != 'FORBIDDEN') rethrow;
      if (mounted) setState(() => _step = _Step.refused);
      rethrow;
    }
    if (!mounted) return;
    switch (admission) {
      case Waiting():
        setState(() => _step = _Step.waiting);
      case Declined():
        setState(() => _step = _Step.declined);
      case Joined(:final me):
        await _welcome(LoginResult(token: signedIn.token, me: me));
    }
  }

  Future<void> _welcome(LoginResult login) async {
    if (!_signedIn!.isNew) return _continue(login);
    final session = ref.read(sessionProvider).value;
    final local = (session?.isLocal ?? false) ? session?.me?.name.trim() : null;
    if (local != null && local.isNotEmpty) {
      // From on-device mode: the name given there.
      final me = await _auth.setName(_server, login.token, local);
      return _continue(LoginResult(token: login.token, me: me));
    }
    _name.text = login.me.name;
    setState(() {
      _login = login;
      _step = _Step.name;
    });
  }

  /// Signs in, or first offers to upload on-device data, which an encrypted
  /// account does not take.
  Future<void> _continue(LoginResult login) async {
    final me = await ref
        .read(sessionProvider.notifier)
        .recognize(
          _server,
          login.me,
          email: widget.link == null ? widget.email : null,
        );
    login = LoginResult(token: login.token, me: me);
    final local = ref.read(sessionProvider).value?.isLocal ?? false;
    if (local && !login.me.encrypted) {
      final summary = await ref.read(importServiceProvider).summary();
      if (!summary.isEmpty && mounted) {
        context.go(Routes.importData, extra: login);
        return;
      }
    }
    await ref
        .read(sessionProvider.notifier)
        .signIn(token: login.token, me: login.me);
  }

  /// Starts the cooldown before asking, and keeps it when the request
  /// fails: every request may send an email and counts towards the
  /// server's hourly limit, so a slow or failed send must not invite more.
  Future<void> _resend() async {
    _startCooldown();
    setState(() => _resending = true);
    try {
      await ref.read(authRepositoryProvider).requestCode(_server, widget.email);
      if (mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(const SnackBar(content: Text('New code sent')));
      }
    } catch (error) {
      if (!mounted) return;
      setState(() => _error = describeError(error));
    } finally {
      if (mounted) setState(() => _resending = false);
    }
  }

  Future<void> _saveName() => _run(() async {
    final name = _name.text.trim();
    if (name.isEmpty) {
      setState(() => _error = 'Tell your friends who you are.');
      return;
    }
    final token = _login!.token;
    final me = await _auth.setName(_server, token, name);
    await _continue(LoginResult(token: token, me: me));
  });

  Widget get _problem => _error == null
      ? const SizedBox.shrink()
      : Padding(
          padding: const EdgeInsets.only(top: 16),
          child: Text(
            _error!,
            style: TextStyle(color: Theme.of(context).colorScheme.error),
          ),
        );

  @override
  Widget build(BuildContext context) => switch (_step) {
    _Step.code => _codeStep(),
    _Step.link => AuthLayout(
      title: 'Sign in',
      subtitle: 'You opened the link from your email.',
      children: [
        FilledButton(
          key: const Key('link-sign-in'),
          onPressed: _busy ? null : _openLink,
          child: const Text('Sign in'),
        ),
        _problem,
        const SizedBox(height: 12),
        TextButton(
          onPressed: _busy ? null : () => context.go(Routes.login),
          child: const Text('Use a code instead'),
        ),
      ],
    ),
    _Step.setup => _setupStep(),
    _Step.joining => AuthLayout(
      title: 'Signing in',
      subtitle: 'One moment…',
      children: [
        if (_busy) const LinearProgressIndicator(),
        _problem,
        if (!_busy) ...[
          const SizedBox(height: 24),
          FilledButton(
            onPressed: () => _run(_enter),
            child: const Text('Try again'),
          ),
        ],
      ],
    ),
    _Step.waiting => _outcome(
      key: const Key('approval-waiting'),
      icon: Icons.hourglass_top_rounded,
      title: 'Waiting for approval',
      message:
          'An administrator has to let you in. You will get an email when '
          'your account is approved. Then sign in again with the same '
          'address.',
    ),
    _Step.declined => _outcome(
      icon: Icons.block_rounded,
      title: 'Request declined',
      message:
          'An administrator of this server declined your request. Ask them '
          'if you think this is a mistake.',
    ),
    _Step.refused => _outcome(
      icon: Icons.mail_lock_outlined,
      title: 'You need an invitation',
      message: _error ?? '',
    ),
    _Step.name => AuthLayout(
      title: 'Welcome aboard',
      subtitle: 'What should your friends call you?',
      children: [
        TextField(
          key: const Key('name-field'),
          controller: _name,
          autofocus: true,
          textCapitalization: TextCapitalization.words,
          autofillHints: const [AutofillHints.name],
          textInputAction: TextInputAction.done,
          onSubmitted: (_) => _saveName(),
          decoration: const InputDecoration(
            labelText: 'Your name',
            prefixIcon: Icon(Icons.badge_outlined),
          ),
        ),
        _problem,
        const SizedBox(height: 24),
        FilledButton(
          onPressed: _busy ? null : _saveName,
          child: const Text('Get started'),
        ),
      ],
    ),
  };

  Widget _outcome({
    Key? key,
    required IconData icon,
    required String title,
    required String message,
  }) => AuthLayout(
    key: key,
    title: title,
    subtitle: message,
    children: [
      Icon(icon, size: 56, color: Theme.of(context).colorScheme.primary),
      const SizedBox(height: 24),
      FilledButton.tonal(
        onPressed: () => context.go(Routes.login),
        child: const Text('Back to sign in'),
      ),
    ],
  );

  Widget _setupStep() => AuthLayout(
    title: 'Set up this server',
    subtitle:
        'It has no administrator yet. Whoever runs it can become one with '
        'the setup token from the server settings (AUTH_SETUP_TOKEN).',
    children: [
      TextField(
        key: const Key('setup-token'),
        controller: _setup,
        autocorrect: false,
        enableSuggestions: false,
        textInputAction: TextInputAction.done,
        onSubmitted: (_) => _becomeAdministrator(),
        decoration: const InputDecoration(
          labelText: 'Setup token',
          prefixIcon: Icon(Icons.admin_panel_settings_outlined),
        ),
      ),
      _problem,
      const SizedBox(height: 24),
      FilledButton(
        key: const Key('setup-continue'),
        onPressed: _busy ? null : _becomeAdministrator,
        child: const Text('Become administrator'),
      ),
      const SizedBox(height: 8),
      TextButton(
        key: const Key('setup-skip'),
        onPressed: _busy ? null : () => _run(_join),
        child: const Text('I do not run this server'),
      ),
    ],
  );

  Widget _codeStep() => PopScope(
    canPop: false,
    onPopInvokedWithResult: (didPop, _) {
      if (!didPop) context.go(Routes.login);
    },
    child: AuthLayout(
      showBack: true,
      title: 'Check your inbox',
      subtitle: 'Enter the code we sent to ${widget.email}.',
      children: [
        OtpInput(controller: _code, enabled: !_busy, onCompleted: _verify),
        _problem,
        const SizedBox(height: 24),
        SizedBox(
          height: 4,
          child: _busy ? const LinearProgressIndicator() : null,
        ),
        const SizedBox(height: 12),
        Wrap(
          alignment: WrapAlignment.spaceBetween,
          children: [
            TextButton(
              onPressed: _busy ? null : () => context.go(Routes.login),
              child: const Text('Use another email'),
            ),
            TextButton(
              onPressed: _cooldown > 0 || _busy || _resending ? null : _resend,
              child: Text(
                _cooldown > 0 ? 'Resend in ${_cooldown}s' : 'Resend code',
              ),
            ),
          ],
        ),
      ],
    ),
  );
}
