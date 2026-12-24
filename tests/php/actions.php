<?php

// The custom classes that the tests put in links.

namespace App\Data {
    final class Guest
    {
        public function __construct(
            public readonly string $email,
            public readonly ?string $name,
            protected int $account = 7,
            private bool $newsletter = true,
        ) {}
    }
}

namespace App\Actions {
    use App\Data\Guest;
    use MagicLink\Actions\ActionAbstract;
    use MagicLink\Actions\LoginAction;

    class Invite extends ActionAbstract
    {
        public string $note = 'Grüße, 世界 🎉 "quoted" / \\ ; } {';

        protected array $tags = ['a', 'key' => 1.5, 9 => [false, null, -3]];

        public function __construct(private readonly Guest $guest, private readonly string $next) {}

        public function run()
        {
            return [
                'note' => $this->note,
                'tags' => $this->tags,
                'guest' => print_r($this->guest, true),
                'next' => $this->next,
                'link' => $this->magiclinkId,
            ];
        }
    }

    class WelcomeLogin extends LoginAction {}
}
