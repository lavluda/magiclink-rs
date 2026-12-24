<?php

// Opens links that Rust made. Reads {"now", "links": {name: row}} from stdin and prints what PHP sees.

use Carbon\Carbon;
use Illuminate\Support\Facades\DB;
use MagicLink\MagicLink;
use Symfony\Component\HttpFoundation\Response;

require __DIR__.'/bootstrap.php';

$input = json_decode(stream_get_contents(STDIN), true, 512, JSON_THROW_ON_ERROR);
Carbon::setTestNow(Carbon::createFromTimestamp($input['now']));

file_put_contents($temporary.'/größe.txt', 'file content');
file_put_contents($temporary.'/views/welcome.blade.php', 'Hello {{ $name }}');

// Records the login instead of a real guard.
$app->instance('auth', $auth = new class
{
    public array $logins = [];

    public function guard($name = null)
    {
        return new class($this, $name)
        {
            public function __construct(private $auth, private $name) {}

            public function loginUsingId($id, $remember)
            {
                $this->auth->logins[] = [$this->name, $id, $remember];
            }
        };
    }
});

function describe(mixed $result): mixed
{
    if ($result instanceof Illuminate\View\View) {
        return $result->render();
    }
    if (! $result instanceof Response) {
        return $result;
    }

    ob_start();
    $result->sendContent();

    return [
        'class' => $result::class,
        'status' => $result->getStatusCode(),
        'location' => $result->headers->get('Location'),
        'disposition' => $result->headers->get('Content-Disposition'),
        'test' => $result->headers->get('X-Test'),
        'text' => ob_get_clean(),
    ];
}

$seen = [];
foreach ($input['links'] as $name => $row) {
    $code = $row['try_code'] ?? null;
    unset($row['try_code']);
    $token = $row['id'].':'.$row['token'];
    $row['available_at'] = $row['available_at'] ? Carbon::createFromTimestamp($row['available_at'])->toDateTimeString() : null;
    DB::table('magic_links')->insert($row);

    $auth->logins = [];
    $link = MagicLink::getValidMagicLinkByToken($token);
    if (! $link) {
        $seen[$name] = 'not valid';

        continue;
    }
    if ($link->access_code !== null) {
        $seen[$name] = (new ReflectionMethod($link, 'checkAccessCode'))->invoke($link, $code);

        continue;
    }

    try {
        $link->visited();
        $result = describe(MagicLink::getMagicLinkByToken($token)->run());
        $seen[$name] = ['result' => $result, 'logins' => $auth->logins];
    } catch (\MagicLink\Exceptions\LegacyActionFormatException $e) {
        $seen[$name] = $e->getPrevious()->getMessage();
    }
}

echo json_encode($seen, JSON_THROW_ON_ERROR);
