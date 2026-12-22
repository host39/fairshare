import 'package:splitspends/core/models/json.dart';

/// A personal access token, as the server lists it.
class ApiToken {
  const ApiToken({
    required this.id,
    required this.name,
    required this.createdAt,
    required this.expiresAt,
    this.canWrite = false,
    this.lastUsedAt,
  });

  factory ApiToken.fromJson(JsonMap json) => ApiToken(
    id: json['id'] as String,
    name: json['name'] as String,
    createdAt: json['createdAt'] as String,
    expiresAt: json['expiresAt'] as String,
    canWrite: (json['scopes'] as List).contains('write'),
    lastUsedAt: json['lastUsedAt'] as String?,
  );

  final String id;
  final String name;
  final String createdAt;
  final String expiresAt;

  /// Without it the token only reads.
  final bool canWrite;
  final String? lastUsedAt;
}

/// A token just created. The secret is shown only now.
class NewToken {
  const NewToken({required this.secret, required this.token});

  factory NewToken.fromJson(JsonMap json) => NewToken(
    secret: json['token'] as String,
    token: ApiToken.fromJson(json['accessToken'] as JsonMap),
  );

  final String secret;
  final ApiToken token;
}

/// What someone asks for when they create a token.
class TokenInput {
  const TokenInput({
    required this.name,
    required this.canWrite,
    required this.days,
  });

  final String name;
  final bool canWrite;
  final int days;
}
