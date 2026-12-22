import 'dart:convert';

import 'package:http/http.dart' as http;

import 'package:splitspends/core/models/json.dart';

/// A server that lies: what it answers goes through [change] first, with the
/// request's method and path.
class Meddler extends http.BaseClient {
  final _inner = http.Client();

  JsonMap Function(String request, JsonMap body)? change;

  @override
  Future<http.StreamedResponse> send(http.BaseRequest request) async {
    final answer = await _inner.send(request);
    final isJson = '${answer.headers['content-type']}'.contains('json');
    if (change == null || !isJson) return answer;
    final body = jsonDecode(await answer.stream.bytesToString()) as JsonMap;
    final changed = change!('${request.method} ${request.url.path}', body);
    return http.StreamedResponse(
      Stream.value(utf8.encode(jsonEncode(changed))),
      answer.statusCode,
      headers: {'content-type': 'application/json'},
    );
  }

  @override
  void close() => _inner.close();
}
