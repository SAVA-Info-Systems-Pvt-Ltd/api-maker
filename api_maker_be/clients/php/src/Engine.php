<?php

declare(strict_types=1);

namespace ApiMaker;

/**
 * The engine of a project, from PHP : found (AM_ENGINE_PATH, else api_maker_be on the PATH, else the npm launcher),
 * attached (the running one of the folder, else one started), described by its .run/engine.json. The rules are the
 * ones of every adapter (clients/spec).
 *
 *     $url = \ApiMaker\Engine::engineUrl(getenv('SUPABASE_URL'));
 *     // Give $url to your Supabase client of PHP, with your Supabase keys.
 */
final class Engine
{
    /** Whether a URL is one of this machine, where an engine next to the app answers. */
    public static function isLocal(string $url): bool
    {
        $host = parse_url($url, PHP_URL_HOST);
        if (!is_string($host)) {
            return false;
        }
        return in_array(trim($host, '[]'), ['127.0.0.1', 'localhost', '::1'], true);
    }

    /** The api_maker folder of the app : the one named, else API_MAKER_PROJECT, else ./api_maker. Null without config.toml. */
    public static function projectFolder(?string $named = null, ?string $cwd = null): ?string
    {
        $fromEnvironment = getenv('API_MAKER_PROJECT');
        $name = ($named !== null && $named !== '') ? $named : (($fromEnvironment !== false && $fromEnvironment !== '') ? $fromEnvironment : 'api_maker');
        $folder = self::isAbsolute($name) ? $name : ($cwd ?? getcwd()) . DIRECTORY_SEPARATOR . $name;
        if (!is_file($folder . DIRECTORY_SEPARATOR . 'config.toml')) {
            return null;
        }
        return realpath($folder) ?: $folder;
    }

    /** Whether a path starts at the root of the disk : /x, \x or C:\x. */
    private static function isAbsolute(string $path): bool
    {
        return str_starts_with($path, '/') || str_starts_with($path, '\\') || preg_match('~^[A-Za-z]:[\\\\/]~', $path) === 1;
    }

    /** @return list<string> How the engine's commands are run : AM_ENGINE_PATH, else api_maker_be on the PATH, else npx. */
    public static function engineCommand(): array
    {
        $named = getenv('AM_ENGINE_PATH');
        if ($named !== false && $named !== '') {
            return [$named, 'project'];
        }
        $windows = PHP_OS_FAMILY === 'Windows';
        $program = self::onPath($windows ? 'api_maker_be.exe' : 'api_maker_be');
        if ($program !== null) {
            return [$program, 'project'];
        }
        $npx = self::onPath($windows ? 'npx.cmd' : 'npx');
        if ($npx !== null) {
            return [$npx, '--no-install', 'api-maker'];
        }
        throw new \RuntimeException('The API Maker engine is not found : set AM_ENGINE_PATH to an api_maker_be program, or install the engine package (npm install ' . Names::ENGINE_PACKAGE . ').');
    }

    private static function onPath(string $name): ?string
    {
        foreach (explode(PATH_SEPARATOR, (string) getenv('PATH')) as $folder) {
            if ($folder !== '' && is_file($folder . DIRECTORY_SEPARATOR . $name)) {
                return $folder . DIRECTORY_SEPARATOR . $name;
            }
        }
        return null;
    }

    /** @return array<string, mixed> The description an engine printed : lines may come first, the JSON object starts at the first {. */
    public static function describe(string $printed): array
    {
        $start = strpos($printed, '{');
        $end = strrpos($printed, '}');
        if ($start === false || $end === false) {
            throw new \RuntimeException('The engine did not describe itself : ' . trim($printed));
        }
        $described = json_decode(substr($printed, $start, $end - $start + 1), true);
        if (!is_array($described)) {
            throw new \RuntimeException('The description of the engine is no JSON : ' . trim($printed));
        }
        return $described;
    }

    /** @return array<string, mixed> The running engine of a folder, else one started : what its .run/engine.json says. */
    public static function attach(string $folder): array
    {
        $command = array_merge(self::engineCommand(), ['attach', '--json', '--dir=' . $folder]);
        // What the engine says on its errors goes to a file : an engine which says much there never waits for a reader.
        $errors = tempnam(sys_get_temp_dir(), 'am-attach-');
        if ($errors === false) {
            throw new \RuntimeException('The engine could not be started : no temporary file.');
        }
        try {
            $process = proc_open($command, [0 => ['pipe', 'r'], 1 => ['pipe', 'w'], 2 => ['file', $errors, 'w']], $pipes);
            if (!is_resource($process)) {
                throw new \RuntimeException('The engine could not be started.');
            }
            fclose($pipes[0]);
            $printed = stream_get_contents($pipes[1]);
            fclose($pipes[1]);
            if (proc_close($process) !== 0) {
                throw new \RuntimeException('The engine could not be attached : ' . trim((string) file_get_contents($errors)));
            }
            return self::describe((string) $printed);
        } finally {
            if (is_file($errors)) {
                unlink($errors);
            }
        }
    }

    /**
     * The URL a Supabase client of the app is given : the engine of the folder's address when the mode and the URL say
     * so (attached, started when it does not run), the URL as it is otherwise.
     *
     * @param array{engine?: string, project?: string} $options engine : auto (default), local, remote or off
     */
    public static function engineUrl(string $supabaseUrl, array $options = []): string
    {
        $mode = getenv('API_MAKER') === 'off' ? 'off' : ($options['engine'] ?? 'auto');
        if ($mode === 'off' || $mode === 'remote') {
            return $supabaseUrl;
        }
        $folder = self::projectFolder($options['project'] ?? null);
        if ($folder === null || ($mode === 'auto' && !self::isLocal($supabaseUrl))) {
            return $supabaseUrl;
        }
        $engine = self::attach($folder);
        return is_string($engine['api'] ?? null) ? $engine['api'] : $supabaseUrl;
    }
}
