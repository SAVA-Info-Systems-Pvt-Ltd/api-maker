<!-- names:title -->
# github.com/sava-info-systems/api-maker-client/v4 : Go
<!-- /names:title -->

Keep your Supabase client of Go, and run your project on the API Maker engine of your app's `api_maker/` folder.

<!-- names:install -->
```sh
go get github.com/sava-info-systems/api-maker-client/v4
```

```go
import (
    apimaker "github.com/sava-info-systems/api-maker-client/v4"
    "github.com/supabase-community/supabase-go"
)
```
<!-- /names:install -->

```go
url, err := apimaker.EngineURL(os.Getenv("SUPABASE_URL"), apimaker.Options{})
if err != nil { log.Fatal(err) }
client, err := supabase.NewClient(url, os.Getenv("SUPABASE_ANON_KEY"), nil)
```

- For a local URL, the engine of `./api_maker` is attached first (started when it does not run), and its address is
  given back. The keys stay yours : the engine takes the same ones.
- `apimaker.Options{Engine: "auto" | "local" | "remote" | "off", Project: "./api_maker"}` : only when the defaults do
  not fit.
- `API_MAKER=off` : the URL as it is, plain Supabase, in one variable.
- The engine : `AM_ENGINE_PATH` (an `api_maker_be` program), else `api_maker_be` on the `PATH`, else `npx api-maker`.
- The package needs only Go's own library : it goes with `supabase-go`, `postgrest-go` or any client.

The rules are the ones of every adapter of API Maker (`clients/spec`). Tests : `go test ./...`.
