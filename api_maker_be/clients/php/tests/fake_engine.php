<?php
// The fake engine of tests/GTest.php : the router of PHP's own server (`php -S`). Each request is written to the file
// FAKE_LOG names ; what it is answered is chosen by the call and the `case` of its first argument (FAKE_ANSWER, a JSON
// object : a call or a case → `{"json": …}`, `{"lines": […]}` or `{"status": n, "text": "…"}`).
declare(strict_types=1);

$call = substr((string) parse_url($_SERVER['REQUEST_URI'], PHP_URL_PATH), strlen('/am/v1/sys/'));
$args = json_decode((string) file_get_contents('php://input'), true) ?? [];
$headers = [];
foreach ($_SERVER as $name => $value) {
    if (str_starts_with($name, 'HTTP_')) {
        $headers[strtolower(str_replace('_', '-', substr($name, 5)))] = $value;
    }
}
file_put_contents((string) getenv('FAKE_LOG'), json_encode(['call' => $call, 'args' => $args, 'headers' => $headers]) . "\n", FILE_APPEND | LOCK_EX);
$answers = json_decode((string) file_get_contents((string) getenv('FAKE_ANSWER')), true);
$case = is_array($args[0] ?? null) ? ($args[0]['case'] ?? null) : null;
$answer = $answers[$case ?? ''] ?? $answers[$call] ?? $answers['*'];
if (isset($answer['lines'])) {
    header('content-type: application/x-ndjson; charset=utf-8');
    foreach ($answer['lines'] as $line) {
        echo $line, "\n";
        flush();
    }
    return true;
}
if (isset($answer['status'])) {
    http_response_code($answer['status']);
    header('content-type: text/html');
    echo $answer['text'];
    return true;
}
header('content-type: application/json');
echo json_encode($answer['json'], JSON_UNESCAPED_SLASHES | JSON_PRESERVE_ZERO_FRACTION);
return true;
