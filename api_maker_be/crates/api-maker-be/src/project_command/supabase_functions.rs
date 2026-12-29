//! `supabase functions …` : the Edge Functions of `supabase/functions`, and the copies the engine serves (`api_maker/edge_functions`).

use am_core::supabase::config_file::{Toml, write_keys};
use am_core::supabase::{functions, importer};

use super::{Failure, Options, absolute, checked_name, confirmed, context_of, err, out, supabase_folder};

/// `supabase functions new <name> [--auth none|apikey|user]`.
pub(super) fn new(options: &Options, name: &str) -> Result<(), Failure> {
    let name = checked_name(name)?;
    let auth = options.get("auth").unwrap_or("apikey");
    if !["none", "apikey", "user"].contains(&auth) {
        return Err(Failure::Usage(format!("--auth is none, apikey or user, not {auth}")));
    }
    let folder = supabase_folder(options)?.join("functions").join(name);
    if folder.exists() {
        return Err(Failure::Usage(format!("{} exists already", folder.display())));
    }
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    let text = format!(
        "// {name} : an Edge Function, served by API Maker at /functions/v1/{name}.\n\
Deno.serve(async (req) => {{\n    const {{ name }} = await req.json().catch(() => ({{ name: 'world' }}))\n    return Response.json({{ message: `Hello ${{name}}!` }})\n}})\n"
    );
    std::fs::write(folder.join("index.ts"), text).map_err(|error| error.to_string())?;
    // Nobody has to say who they are : the gateway passes every request on.
    if auth == "none" {
        let own = absolute(&options.folder())?;
        write_keys(&own, &format!("functions.{name}"), &[("verify_jwt", Some(Toml::Bool(false)))])
            .map_err(|error| format!("{} : {error}", own.display()))?;
    }
    out(&format!("Created new Function at {}\n", folder.display()));
    Ok(())
}

/// `supabase functions list [-o json]`.
pub(super) fn list(options: &Options) -> Result<(), Failure> {
    let context = context_of(&options.folder())?;
    let listed = functions::listed(&context);
    if options.wants_json() {
        out(&format!("{}\n", serde_json::to_string_pretty(&listed).unwrap_or_default()));
        return Ok(());
    }
    for function in listed.as_array().into_iter().flatten() {
        out(&format!(
            "{:<24} verify_jwt={:<5} {}\n",
            function["name"].as_str().unwrap_or_default(),
            function["verify_jwt"].as_bool().unwrap_or(true),
            function["file"].as_str().unwrap_or_default()
        ));
    }
    Ok(())
}

/// `supabase functions deploy [<name> …] [--no-verify-jwt] [--prune]` : the engine serves what `supabase/functions` holds now.
pub(super) fn deploy(options: &Options, names: &[&str]) -> Result<(), Failure> {
    let folder = absolute(&options.folder())?;
    let names: Vec<String> =
        names.iter().map(|name| checked_name(name).map(str::to_owned)).collect::<Result<_, _>>()?;
    let deployed = importer::deploy_functions(&folder, &names, options.flag("yes"))?;
    if deployed.functions.is_empty() {
        return Err(Failure::Usage("No Functions specified or found in supabase/functions".to_owned()));
    }
    if options.flag("no-verify-jwt") {
        for name in &deployed.functions {
            write_keys(&folder, &format!("functions.{name}"), &[("verify_jwt", Some(Toml::Bool(false)))])
                .map_err(|error| format!("{} : {error}", folder.display()))?;
        }
    }
    let context = context_of(&folder)?;
    let served = functions::names(&context);
    let (on, off): (Vec<&String>, Vec<&String>) = deployed.functions.iter().partition(|name| served.contains(name));
    let said = |names: &[&String]| names.iter().map(|name| name.as_str()).collect::<Vec<_>>().join(", ");
    if !off.is_empty() {
        err(&format!("Switched off in the settings ([functions.<name>] enabled = false) : {}\n", said(&off)));
    }
    if !on.is_empty() {
        out(&format!("Deployed Functions on project {}: {}\n", context.project.name, said(&on)));
    }
    if options.flag("prune") && !deployed.others.is_empty() {
        let asks = format!(
            "Delete these functions, which supabase/functions does not have?\n  {}\n",
            deployed.others.join("\n  ")
        );
        if confirmed(options, &asks, false) {
            for name in &deployed.others {
                importer::remove_function(&folder, name)?;
                out(&format!("Deleted Function: {name}\n"));
            }
        }
    }
    Ok(())
}

/// `supabase functions delete <name>` : the engine serves it no longer ; `supabase/functions` stays as it is.
pub(super) fn delete(options: &Options, name: &str) -> Result<(), Failure> {
    let folder = absolute(&options.folder())?;
    if !importer::remove_function(&folder, checked_name(name)?)? {
        return Err(Failure::Check(format!("Function {name} does not exist on this project.")));
    }
    out(&format!("Deleted Function {name} from project {}.\n", context_of(&folder)?.project.name));
    Ok(())
}

/// `supabase functions download [<name>]` : what the engine serves, into `supabase/functions`.
pub(super) fn download(options: &Options, name: Option<&str>) -> Result<(), Failure> {
    let folder = absolute(&options.folder())?;
    let name = name.map(checked_name).transpose()?;
    let (mut names, differ) = importer::download_functions(&folder, name, options.flag("yes"))?;
    if !differ.is_empty() {
        let asks = format!("Write over these files?\n  {}\n", differ.join("\n  "));
        if !confirmed(options, &asks, false) {
            return Err(Failure::Check(format!(
                "Not the same in supabase/functions, and kept (--yes writes over them) :\n  {}",
                differ.join("\n  ")
            )));
        }
        (names, _) = importer::download_functions(&folder, name, true)?;
    }
    for name in names {
        out(&format!("Downloaded Function {name} to supabase/functions/{name}\n"));
    }
    Ok(())
}
