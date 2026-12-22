import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/features/auth/domain/auth_repository.dart';

/// A server where `ABCD2345` signs a new person in, `KNOWN222` someone who
/// joined before, and every other code is wrong.
class FakeAuth implements AuthRepository {
  FakeAuth({
    this.delay = Duration.zero,
    this.admission,
    this.refusal,
    this.isNewServer = false,
  });

  static const newcomer = 'ABCD2345';
  static const member = 'KNOWN222';
  static const me = Me(
    id: 'u1',
    email: 'ada@example.com',
    name: 'ada',
    defaultCurrency: 'EUR',
  );

  /// How long the server takes to send a code.
  final Duration delay;

  /// What joining answers; the person is in when null.
  final Admission? admission;

  /// Thrown by joining instead.
  ApiError? refusal;
  final bool isNewServer;

  final requested = <String>[];
  final links = <String>[];
  final invites = <String?>[];
  String? setupToken;
  String? named;
  String _email = me.email!;

  @override
  Future<void> requestCode(String serverUrl, String email) async {
    if (delay > Duration.zero) await Future<void>.delayed(delay);
    requested.add('$serverUrl|$email');
    _email = email;
  }

  @override
  Future<SignIn> verifyCode(String serverUrl, String email, String code) async {
    if (code != newcomer && code != member) {
      throw const ApiError(
        status: 401,
        message: 'That code is not valid.',
        code: 'INVALID_CODE',
      );
    }
    return SignIn(token: 'tok', isNew: code == newcomer);
  }

  @override
  Future<SignIn> verifyLink(String serverUrl, String link) async {
    links.add(link);
    return const SignIn(token: 'tok', isNew: false);
  }

  @override
  Future<bool> needsSetup(String serverUrl) async =>
      isNewServer && setupToken == null;

  @override
  Future<void> setUp(String serverUrl, String token, String setupToken) async {
    if (setupToken != 'right') {
      throw const ApiError(
        status: 403,
        message: 'The setup token is wrong.',
        code: 'FORBIDDEN',
      );
    }
    this.setupToken = setupToken;
  }

  @override
  Future<Admission> join(
    String serverUrl,
    String token, {
    String? invite,
  }) async {
    invites.add(invite);
    if (refusal != null) throw refusal!;
    return admission ?? Joined(_person(me.name));
  }

  @override
  Future<Me> setName(String serverUrl, String token, String name) async =>
      _person(named = name);

  Me _person(String name) => Me(
    id: me.id,
    email: _email,
    name: name,
    defaultCurrency: me.defaultCurrency,
  );
}
