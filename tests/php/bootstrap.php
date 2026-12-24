<?php

// Starts the real package in a small Laravel application with its own SQLite database in memory.
// MAGICLINK_AUTOLOAD is the vendor/autoload.php of a project that has cesargb/laravel-magiclink installed.

use Illuminate\Foundation\Application;
use Illuminate\Support\Facades\Facade;
use Illuminate\Support\Facades\Schema;

error_reporting(E_ALL);
set_error_handler(function ($level, $message, $file, $line) {
    throw new ErrorException($message, 0, $level, $file, $line);
}, E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);

$autoload = getenv('MAGICLINK_AUTOLOAD') ?: exit("Set MAGICLINK_AUTOLOAD to a vendor/autoload.php\n");
require $autoload;
require __DIR__.'/actions.php';

const APP_KEY = 'base64:AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=';

$temporary = sys_get_temp_dir().'/magiclink-rs-'.bin2hex(random_bytes(6));
mkdir($temporary.'/views', 0700, true);
register_shutdown_function(fn () => (new Illuminate\Filesystem\Filesystem)->deleteDirectory($temporary));

$app = new Application($temporary);
$app->instance('config', new Illuminate\Config\Repository([
    'app' => ['key' => APP_KEY, 'cipher' => 'AES-256-CBC', 'url' => 'https://php.test'],
    'magiclink' => [
        'allowed_classes' => [App\Data\Guest::class],
        'delete_expired_when_created' => false,
    ],
    'hashing' => ['driver' => 'bcrypt', 'bcrypt' => ['rounds' => 4, 'verify' => true]],
    'database' => [
        'default' => 'memory',
        'connections' => ['memory' => ['driver' => 'sqlite', 'database' => ':memory:', 'prefix' => '']],
    ],
    'filesystems' => [
        'default' => 'files',
        'disks' => ['files' => ['driver' => 'local', 'root' => $temporary, 'throw' => true]],
    ],
    'view' => ['paths' => [$temporary.'/views'], 'compiled' => $temporary],
]));
$app->instance('request', Illuminate\Http\Request::create('https://php.test/'));
Facade::setFacadeApplication($app);

foreach ([
    Illuminate\Database\DatabaseServiceProvider::class,
    Illuminate\Encryption\EncryptionServiceProvider::class,
    Illuminate\Filesystem\FilesystemServiceProvider::class,
    Illuminate\Hashing\HashServiceProvider::class,
    Illuminate\View\ViewServiceProvider::class,
] as $provider) {
    $app->register($provider);
}
$app->boot();

$migrations = glob(dirname((new ReflectionClass(MagicLink\MagicLink::class))->getFileName(), 2).'/databases/migrations/*.php');
sort($migrations);
foreach ($migrations as $file) {
    preg_match('/^class (\w+)/m', file_get_contents($file), $class);
    require $file;
    (new $class[1])->up();
}

Schema::hasTable('magic_links') || exit("The table was not created\n");
