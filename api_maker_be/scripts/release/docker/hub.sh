# shellcheck shell=bash
# The API of Docker Hub (https://hub.docker.com/v2) for publish-to-docker.sh and dockerhub-test.sh, sourced : curl for
# the requests (the trust store of the system ; the Python of python.org on a Mac has none until its "Install
# Certificates" ran), Python 3 for the JSON, offline. A token goes to curl in a file, never on its command line.
#
#   hub_init <folder>             a folder of the caller's own (mode 700) for the answers and the token
#   hub_login <user> <secret>     a token of the API (a personal access token of Docker Hub as <secret>) ; 1 when refused
#   hub_call <method> <path> [<JSON body>]
#                                 the answer in $hub_body (JSON), its HTTP status in $hub_status (000 : no answer) and in
#                                 the file status of the folder
#   hub_json <python expression>  the expression of `data` (the JSON of $hub_body), printed
#   hub_tags <namespace> <name>   every tag of the repository, a line each (none when it does not exist) ; 1 when Docker
#                                 Hub does not answer

hub_folder=""
hub_token=""
hub_body=""
hub_status=""

hub_init() {
    hub_folder=$1
    mkdir -p "$hub_folder"
    chmod 700 "$hub_folder"
}

hub_call() {
    local method=$1 path=$2 body=${3:-}
    local options=(-sS -X "$method" --max-time 60 -A api-maker-release -H 'Accept: application/json'
        -o "$hub_folder/answer.json" -w '%{http_code}')
    if [ -n "$hub_token" ]; then
        (umask 077 && printf 'Authorization: Bearer %s\n' "$hub_token" >"$hub_folder/authorization")
        options+=(-H "@$hub_folder/authorization")
    fi
    if [ -n "$body" ]; then
        (umask 077 && printf '%s' "$body" >"$hub_folder/body.json")
        options+=(-H 'Content-Type: application/json' --data-binary "@$hub_folder/body.json")
    fi
    : >"$hub_folder/answer.json"
    hub_status=$(curl "${options[@]}" "https://hub.docker.com$path" 2>"$hub_folder/curl.err") || hub_status=000
    # (also in a file : a caller that ran this in $( … ) reads the status there)
    printf '%s\n' "$hub_status" >"$hub_folder/status"
    hub_body=$(cat "$hub_folder/answer.json")
    rm -f "$hub_folder/body.json" "$hub_folder/authorization"
}

hub_json() {
    printf '%s' "$hub_body" | python3 -c '
import json, sys
try:
    data = json.loads(sys.stdin.read() or "{}")
except ValueError:
    data = {}
value = eval(sys.argv[1], {"data": data})
print("" if value is None else value)' "$1"
}

# hub_text <text> : the text as a string of JSON.
hub_text() {
    python3 -c 'import json, sys; print(json.dumps(sys.argv[1]))' "$1"
}

hub_login() {
    local user=$1 secret=$2
    hub_token=""
    hub_call POST /v2/auth/token "{\"identifier\": $(hub_text "$user"), \"secret\": $(hub_text "$secret")}"
    if [ "$hub_status" = 200 ]; then
        hub_token=$(hub_json 'data.get("access_token", "")')
    fi
    if [ -z "$hub_token" ]; then
        # (the route before it, which some accounts still need)
        hub_call POST /v2/users/login "{\"username\": $(hub_text "$user"), \"password\": $(hub_text "$secret")}"
        [ "$hub_status" != 200 ] || hub_token=$(hub_json 'data.get("token", "")')
    fi
    [ -n "$hub_token" ]
}

hub_tags() {
    local namespace=$1 name=$2 page=1 next
    while :; do
        hub_call GET "/v2/repositories/$namespace/$name/tags/?page_size=100&page=$page"
        case "$hub_status" in
            200) ;;
            404) return 0 ;;
            *) return 1 ;;
        esac
        hub_json '"\n".join(tag["name"] for tag in data.get("results", []))' | sed '/^$/d'
        next=$(hub_json 'data.get("next") or ""')
        [ -n "$next" ] || return 0
        page=$((page + 1))
    done
}
