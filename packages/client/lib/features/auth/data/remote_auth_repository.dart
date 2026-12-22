import 'package:http/http.dart' as http;

import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/features/auth/domain/auth_repository.dart';

class RemoteAuthRepository implements AuthRepository {
  RemoteAuthRepository(this._http);

  final http.Client _http;

  ApiClient _client(String serverUrl, [String? token]) =>
      ApiClient(serverUrl: serverUrl, token: token, httpClient: _http);

  @override
  Future<void> requestCode(String serverUrl, String email) =>
      _client(serverUrl).post('/api/auth/email/start', {'email': email});

  @override
  Future<SignIn> verifyCode(String serverUrl, String email, String code) =>
      _verify(serverUrl, {'email': email, 'code': code});

  @override
  Future<SignIn> verifyLink(String serverUrl, String link) =>
      _verify(serverUrl, {'token': link});

  Future<SignIn> _verify(String serverUrl, JsonMap proof) =>
      _client(serverUrl).postData('/api/auth/email/verify', proof, (d) {
        final json = d as JsonMap;
        final user = json['user'] as JsonMap;
        return SignIn(
          token: json['token'] as String,
          isNew: user['pending'] as bool,
        );
      });

  @override
  Future<bool> needsSetup(String serverUrl) => _client(serverUrl)
      .getData('/api/auth/setup', (d) => (d as JsonMap)['needsSetup'] as bool);

  @override
  Future<void> setUp(String serverUrl, String token, String setupToken) =>
      _client(
        serverUrl,
        token,
      ).post('/api/auth/email/setup', {'setupToken': setupToken});

  @override
  Future<Admission> join(String serverUrl, String token, {String? invite}) =>
      _client(serverUrl, token).postData('/join', {'invite': ?invite}, (d) {
        final json = d as JsonMap;
        return switch (json['status']) {
          'joined' => Joined(Me.fromJson(json['me'] as JsonMap)),
          'declined' => const Declined(),
          _ => const Waiting(),
        };
      });

  @override
  Future<Me> setName(String serverUrl, String token, String name) => _client(
    serverUrl,
    token,
  ).patchData('/me', {'name': name}, (d) => Me.fromJson(d as JsonMap));
}
