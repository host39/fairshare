import 'package:splitspends/core/log.dart';

/// Error returned by the SplitSpends API (or raised for transport failures).
///
/// Mirrors the error envelope `{ error, code, field?, requestId? }`.
class ApiError implements Exception {
  const ApiError({
    required this.status,
    required this.message,
    this.code = 'INTERNAL_ERROR',
    this.field,
    this.requestId,
    this.hasEnvelope = false,
    this.retryAfter,
  });

  /// Network or parsing failure (no HTTP status).
  const ApiError.network(this.message)
    : status = 0,
      code = 'NETWORK',
      field = null,
      requestId = null,
      hasEnvelope = false,
      retryAfter = null;

  /// The server's certificate or TLS handshake was rejected. Unlike a
  /// network error it is not read as being offline: the server answered,
  /// but cannot be trusted.
  const ApiError.tls(this.message)
    : status = 0,
      code = 'TLS',
      field = null,
      requestId = null,
      hasEnvelope = false,
      retryAfter = null;

  /// Errors raised by on-device code, shaped like the server's.
  const ApiError.validation(String this.field, this.message)
    : status = 400,
      code = 'VALIDATION_ERROR',
      requestId = null,
      hasEnvelope = false,
      retryAfter = null;

  const ApiError.conflict(this.message)
    : status = 409,
      code = 'CONFLICT',
      field = null,
      requestId = null,
      hasEnvelope = false,
      retryAfter = null;

  ApiError.notFound(String what)
    : status = 404,
      code = 'ENTITY_NOT_FOUND',
      message = '$what not found.',
      field = null,
      requestId = null,
      hasEnvelope = false,
      retryAfter = null;

  /// A feature that needs a server connection.
  const ApiError.needsServer(this.message)
    : status = 501,
      code = 'NEEDS_SERVER',
      field = null,
      requestId = null,
      hasEnvelope = false,
      retryAfter = null;

  factory ApiError.fromJson(
    int status,
    Map<String, dynamic> json, {
    Duration? retryAfter,
  }) {
    return ApiError(
      status: status,
      message: (json['error'] as String?) ?? 'Something went wrong.',
      code: (json['code'] as String?) ?? codeFor(status),
      field: json['field'] as String?,
      requestId: json['requestId'] as String?,
      hasEnvelope: json['error'] is String && json['code'] is String,
      retryAfter: retryAfter,
    );
  }

  final int status;
  final String message;
  final String code;
  final String? field;
  final String? requestId;

  /// True when the API itself answered with its error envelope. Without it
  /// the answer came from something in front of the API (a proxy, a CDN or
  /// a wrong address) and says nothing about the request.
  final bool hasEnvelope;

  /// How long the server asked clients to wait (the Retry-After header).
  final Duration? retryAfter;

  /// The session is over. A 401 that only asks for a fresh sign-in keeps it.
  bool get isUnauthorized => status == 401 && !needsRecentSignIn;
  bool get isNetwork => code == 'NETWORK';
  bool get isTls => code == 'TLS';
  bool get isAiDisabled => code == 'AI_DISABLED';

  /// The server wants a fresh sign-in before it does this.
  bool get needsRecentSignIn => code == 'REAUTH_REQUIRED';
  bool get needsServer => code == 'NEEDS_SERVER';

  /// The code for an answer without the error envelope.
  static String codeFor(int status) => switch (status) {
    401 => 'UNAUTHORIZED',
    403 => 'FORBIDDEN',
    404 => 'NOT_FOUND',
    409 => 'CONFLICT',
    400 => 'VALIDATION_ERROR',
    429 => 'RATE_LIMITED',
    // Proxies answer these for timeouts and outages; only the API's own
    // code says which capability is unavailable.
    502 || 503 || 504 => 'UNAVAILABLE',
    _ => 'INTERNAL_ERROR',
  };

  @override
  String toString() => message;
}

/// Human friendly message for any thrown error.
String describeError(Object error) {
  if (error is ApiError) {
    if (error.isNetwork) {
      return 'Cannot reach the server. Check your connection.';
    }
    return error.message;
  }
  log('app.error.unexpected', error: error);
  return 'Something went wrong.';
}
