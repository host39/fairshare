import 'package:splitspends/core/models/user.dart';

/// Someone who proved their email address and joined.
class LoginResult {
  const LoginResult({required this.token, required this.me});

  final String token;
  final Me me;
}

/// A session of an account that may not have joined yet.
class SignIn {
  const SignIn({required this.token, required this.isNew});

  final String token;

  /// The account waits to be let in, see [AuthRepository.join].
  final bool isNew;
}

/// What became of someone who wants to join.
sealed class Admission {
  const Admission();
}

final class Joined extends Admission {
  const Joined(this.me);

  final Me me;
}

/// An administrator or manager has to approve the person.
final class Waiting extends Admission {
  const Waiting();
}

final class Declined extends Admission {
  const Declined();
}

/// Email sign-in against a server (connected mode). Takes the server
/// explicitly because it is chosen on the login screen before any session
/// exists.
abstract interface class AuthRepository {
  Future<void> requestCode(String serverUrl, String email);

  Future<SignIn> verifyCode(String serverUrl, String email, String code);

  /// Signs in with the token of the link in the email.
  Future<SignIn> verifyLink(String serverUrl, String link);

  /// True while the server has no administrator.
  Future<bool> needsSetup(String serverUrl);

  /// Makes the account the first administrator.
  Future<void> setUp(String serverUrl, String token, String setupToken);

  /// Asks to use the server. [invite], from a group invite link, lets a new
  /// person in on invite-only servers. Asking again is fine.
  Future<Admission> join(String serverUrl, String token, {String? invite});

  Future<Me> setName(String serverUrl, String token, String name);
}
