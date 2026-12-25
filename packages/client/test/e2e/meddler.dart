import 'dart:convert';

import 'package:http/http.dart' as http;

import 'package:fairshare/core/models/json.dart';

/// A server that lies: what it answers goes through [change] first, with the
/// request's method and path. [instead] holds answers to requests that never
/// reach the real server.
class Meddler extends http.BaseClient {
  final _inner = http.Client();

  JsonMap Function(String request, JsonMap body)? change;
  final instead = <String, (int, JsonMap)>{};

  /// Every request, with the text it carried.
  final sent = <(String, String)>[];

  @override
  Future<http.StreamedResponse> send(http.BaseRequest request) async {
    final name = '${request.method} ${request.url.path}';
    sent.add((name, request is http.Request ? request.body : ''));
    if (instead[name] case (final status, final body)) {
      return _json(body, status);
    }
    final answer = await _inner.send(request);
    final isJson = '${answer.headers['content-type']}'.contains('json');
    if (change == null || !isJson) return answer;
    final body = jsonDecode(await answer.stream.bytesToString()) as JsonMap;
    return _json(change!(name, body), answer.statusCode);
  }

  static http.StreamedResponse _json(JsonMap body, int status) =>
      http.StreamedResponse(
        Stream.value(utf8.encode(jsonEncode(body))),
        status,
        headers: {'content-type': 'application/json'},
      );

  @override
  void close() => _inner.close();
}
