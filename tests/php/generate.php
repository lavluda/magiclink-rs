<?php

// Records links that the PHP package makes: php tests/php/generate.php > tests/fixtures/php_links_<version>.json

use App\Actions\Invite;
use App\Actions\WelcomeLogin;
use App\Data\Guest;
use Carbon\Carbon;
use Illuminate\Auth\GenericUser;
use Illuminate\Http\RedirectResponse;
use Illuminate\Http\Response;
use Illuminate\Support\Facades\DB;
use MagicLink\Actions\ControllerAction;
use MagicLink\Actions\DownloadFileAction;
use MagicLink\Actions\InlineFileAction;
use MagicLink\Actions\LoginAction;
use MagicLink\Actions\ResponseAction;
use MagicLink\Actions\ViewAction;
use MagicLink\MagicLink;

require __DIR__.'/bootstrap.php';

Carbon::setTestNow(Carbon::createFromTimestamp(1_800_000_000));

$user = new GenericUser(['id' => 42]);
$link = fn ($action, $lifetime = 60, $visits = 3) => MagicLink::create($action, $lifetime, $visits);

$links = [
    'login' => $link(new LoginAction($user)),
    'login_full' => $link((new LoginAction(
        new GenericUser(['id' => '0190-äö']),
        new RedirectResponse("https://app.test/a?b=1&c='x'\"<ü>", 303),
        'admin'
    ))->remember()),
    'login_subclass' => $link(new WelcomeLogin($user, new RedirectResponse('/home', 301), 'web')),
    'text' => $link(new ResponseAction('<p>Grüße, 世界 🎉</p>')),
    'json' => $link(new ResponseAction(["items" => [1, "zwei", null], "ok" => true, 'url' => 'a/b'])),
    'response_object' => $link(new ResponseAction(new Response('teapot', 418))),
    'closure' => $link(new ResponseAction(fn () => 'from a closure')),
    'download' => $link((new DownloadFileAction('reports/größe.txt', 'report.txt', ['X-Test' => 'yes']))->disk('files')),
    'inline' => $link(new InlineFileAction('plain.txt')),
    'view' => $link(new ViewAction('welcome', ['name' => 'Zoë'])),
    'controller' => $link(new ControllerAction('App\Http\ReportController', 'show')),
    'custom' => $link(new Invite(new Guest('guest@app.test', null), 'https://app.test/next')),
    'forever' => $link(new ResponseAction('x'), null, null),
    'lifetime_zero' => $link(new ResponseAction('x'), 0, null),
    'access_code' => $link(new ResponseAction('x'))->protectWithAccessCode('pässword 1'),
];

for ($visit = 0; $visit < 3; $visit++) {
    ($links['used_up'] ??= $link(new ResponseAction('x')))->visited();
}

$rows = [];
foreach ($links as $name => $made) {
    $row = (array) DB::table('magic_links')->find($made->id);
    $rows[$name] = [
        'id' => $row['id'],
        'token' => $row['token'],
        'action' => $row['action'],
        'num_visits' => $row['num_visits'],
        'max_visits' => $row['max_visits'],
        'available_at' => $row['available_at'] ? Carbon::parse($row['available_at'], 'UTC')->timestamp : null,
        'access_code' => $row['access_code'],
        'path' => sprintf('%s%s%s', $made->id, urlencode(':'), $made->token),
    ];
}

echo json_encode(['key' => APP_KEY, 'now' => 1_800_000_000, 'links' => $rows],
    JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";
