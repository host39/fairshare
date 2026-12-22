import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/models/user.dart';

/// Who may create an account on the server.
enum SignupMode {
  open('Open', 'Anyone with an email address can sign up.'),
  invite(
    'Invite',
    'The allowed list, people a member added by email, people with a '
        'group invite link, and people an administrator or manager approved.',
  ),
  approval(
    'Approval',
    'Anyone can ask to join; an administrator or manager approves them '
        'first. The allowed list joins without waiting.',
  ),
  closed(
    'Closed',
    'Nobody new can sign up, not even the allowed list. Existing accounts '
        'still sign in.',
  );

  const SignupMode(this.label, this.description);

  final String label;
  final String description;

  /// Null for a mode this app does not know, such as one a newer server
  /// added; guessing one would rewrite the server's policy on the next save.
  static SignupMode? named(String? name) =>
      values.where((m) => m.name == name).firstOrNull;
}

/// Sign-up mode plus the allowed list of emails and `@domains`.
class SignupSettings {
  const SignupSettings({
    required this.mode,
    this.allowed = const [],
    this.unknownMode,
  });

  factory SignupSettings.fromJson(JsonMap json) {
    final name = json['mode'] as String?;
    final mode = SignupMode.named(name);
    return SignupSettings(
      mode: mode,
      allowed: (json['allowed'] as List? ?? const []).cast<String>(),
      unknownMode: mode == null ? name : null,
    );
  }

  /// Null when the server uses a mode this app does not know.
  final SignupMode? mode;
  final List<String> allowed;

  /// The server's own name for a mode this app does not know, sent back
  /// unchanged so saving the allowed list keeps the server's mode.
  final String? unknownMode;

  JsonMap toJson() => {'mode': mode?.name ?? unknownMode, 'allowed': allowed};
}

/// Someone who proved their email and waits to join (or was decided).
class SignupRequest {
  const SignupRequest({
    required this.id,
    required this.email,
    required this.name,
    required this.status,
    required this.requestedAt,
  });

  factory SignupRequest.fromJson(JsonMap json) => SignupRequest(
    id: json['id'] as String,
    email: json['email'] as String,
    name: (json['name'] as String?) ?? '',
    status: (json['status'] as String?) ?? 'pending',
    requestedAt: DateTime.tryParse('${json['requestedAt']}') ?? DateTime.now(),
  );

  final String id;
  final String email;
  final String name;
  final String status;
  final DateTime requestedAt;

  String get label => name.trim().isEmpty ? email : name;
}

/// Which accounts to list.
enum AccountStatus {
  active('Active'),
  waiting('Waiting'),
  disabled('Disabled');

  const AccountStatus(this.label);

  final String label;
}

/// An account as administrators see it. Its [id] is not the id of the person
/// that expenses name, so [email] tells whose it is.
class Account {
  const Account({
    required this.id,
    required this.name,
    required this.email,
    required this.role,
    this.status = AccountStatus.active,
  });

  factory Account.fromJson(JsonMap json) => Account(
    id: json['id'] as String,
    name: json['displayName'] as String,
    email: (json['email'] as String?) ?? '',
    role: json['role'] as String,
    status: json['disabled'] as bool
        ? AccountStatus.disabled
        : json['pending'] as bool
        ? AccountStatus.waiting
        : AccountStatus.active,
  );

  final String id;
  final String name;
  final String email;
  final String role;
  final AccountStatus status;

  bool get disabled => status == AccountStatus.disabled;

  /// The account as an avatar and a list show it.
  User get user => User(id: id, name: name, email: email);

  bool matches(String query) {
    final text = query.toLowerCase();
    return name.toLowerCase().contains(text) ||
        email.toLowerCase().contains(text);
  }
}

/// Server administration. Every call is checked by the server; managers
/// may only list and decide requests.
abstract interface class AdminRepository {
  Future<SignupSettings> signup();
  Future<SignupSettings> saveSignup(SignupSettings settings);
  Future<List<SignupRequest>> requests({String status = 'pending'});
  Future<SignupRequest> approve(String id);
  Future<SignupRequest> decline(String id);

  /// Every account, by its sign-in name.
  Future<List<Account>> accounts();

  /// A change signs the account out everywhere.
  Future<Account> setRole(String id, String role);
  Future<Account> setDisabled(String id, {required bool disabled});
}
