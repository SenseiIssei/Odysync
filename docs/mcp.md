# Using Odysync from an AI agent

`odysync mcp` is a [Model Context Protocol](https://modelcontextprotocol.io)
server. With it, any MCP client can ask Odysync which updates are available,
how the disks are doing or what could be cleaned up.

It talks over stdin and stdout only. It opens no port, installs no service and
ends when the client closes it. The client starts it by itself, so there is
nothing to run by hand.

**It only looks.** Installing, deleting or changing anything has to be switched
on where the server is configured, see [Allowing changes](#allowing-changes).

## Setting it up

Most clients read a JSON file with this shape:

```json
{
  "mcpServers": {
    "odysync": {
      "command": "C:\\Program Files\\Odysync\\odysync.exe",
      "args": ["mcp"]
    }
  }
}
```

Some editors name the list `servers` and want the kind of server as well:

```json
{
  "servers": {
    "odysync": {
      "type": "stdio",
      "command": "C:\\Program Files\\Odysync\\odysync.exe",
      "args": ["mcp"]
    }
  }
}
```

Clients that are configured in TOML usually take:

```toml
[mcp_servers.odysync]
command = 'C:\Program Files\Odysync\odysync.exe'
args = ["mcp"]
```

`command` is wherever `odysync` is on your machine. If it is on the `PATH`,
`"odysync"` is enough. Where the file is and what the list is called is in the
documentation of your client.

A search for updates asks many sources and can take a minute or more. If your
client gives up on tools sooner, raise its time limit for this server.

## What it can look at

| Tool | What it answers |
|---|---|
| `check_updates` | Updates that pass every safety rule, and on request the ones held back and why |
| `update_history` | Past update attempts and how they ended |
| `list_holds` | Packages that are held or excluded |
| `preview_cleanup` | How much each cleanup category would free |
| `find_duplicates` | Files with the same content in a local folder |
| `find_leftovers` | Dead shortcuts and entries of programs that are gone, or the folders one program left behind (Windows) |
| `who_uses_file` | Which programs have a file, or anything in a folder, in use (Windows) |
| `privacy_settings` | Whether policies restrict the advertising ID, tailored experiences and diagnostic data (Windows) |
| `list_windows_apps` | Your apps from the Microsoft Store and others in its format (Windows) |
| `disk_health` | Condition, temperature and wear of the disks and the battery |
| `list_hardware` | BIOS, graphics, network, drives, printers and more, with driver or firmware version and who has updates |
| `source_status` | Which update sources are there, switched on or paused |
| `self_check` | Odysync's version, whether there is a newer one, and what this server may do |
| `list_changes` | What Odysync changed and whether it can be undone |

Long lists come in pages of 25, duplicates in pages of 10 groups. `page` picks
one. Further pages of a search come from the same search for five minutes.

To see what a program leaves behind, let the agent ask `find_leftovers` for it by
name **before** you uninstall it, and again afterwards. What tells its folders
from others is in its entry in the list of programs, and that is gone by then.
The server remembers the last 16 programs, only in memory and only while it
runs.

`who_uses_file` looks at up to 20,000 files and folders for up to 30 seconds and
says whether that was all, and how many it was not allowed to look at.

What these tools return, such as program names, paths of files and the
condition of your disks, goes to your client and from there to whatever model it
uses. Odysync itself sends none of it anywhere.

## Allowing changes

Add `--allow-changes` to the arguments:

```json
"args": ["mcp", "--allow-changes"]
```

Then there are these tools as well:

| Tool | What it does |
|---|---|
| `plan_updates` | Plans to install the named updates |
| `plan_cleanup` | Plans to delete temporary files and caches |
| `plan_hold`, `plan_release` | Plans to hold a package back, or to lift a hold |
| `plan_undo` | Plans to put back one change |
| `execute_plan` | Carries out one plan |

Every change takes two calls. A `plan_` tool changes nothing. It returns the
exact list and a `plan_id`. Only `execute_plan` with that id does something, and:

- a plan works once, and for five minutes;
- everything is looked at again first. If a version, a hold or a running program
  is no longer as planned, nothing happens and a new plan is needed. For a
  cleanup, a category may have grown a little meanwhile, by up to 100 MB or a
  quarter;
- while another Odysync is installing, installing, cleaning up and undoing are
  refused.

**Odysync cannot tell whether you have seen the plan.** It asks the agent to show
it to you. To be sure, let your client ask you before each call of
`execute_plan`, and do not put that tool on a list of tools that are always
allowed.

### Programs for every user

Programs that are installed for all users of the computer need administrator
rights to be updated. With the installed Odysync on Windows they can be planned
like any other update, and are marked `windows_asks_user`. When the plan is
carried out, Windows asks you once for all of them, and the same helper as in
the app installs them. It only accepts programs from the built-in catalogue and
checks version, checksum and signer itself. An agent cannot answer that question
for you.

If you say no, the rest of the plan is still installed, and such programs cannot
be planned again for ten minutes. Drivers, Windows updates and other sources that
need administrator rights stay blocked; use the app for them.

This needs Odysync in a folder that only administrators can change, which is
where the installer puts it. Anywhere else these updates are listed as blocked.

## What it never does

- Skip a check. Signatures, checksums, holds, exclusions and the rule never to
  downgrade are the same as in the app, and there is no argument to turn one
  off.
- Install a program that is not there yet. It only updates; new programs take
  you, in the app or with `odysync install`.
- Close a program that uses a file, switch a privacy setting on or off, or
  remove a Windows app. Undoing a privacy setting is refused as well. All of that
  takes you, in the app.
- Change settings. The only thing it can write there is a hold, and only with
  `--allow-changes`.
- Switch on a source that is off or paused.
- Take administrator rights. It can only make Windows ask you, see
  [Programs for every user](#programs-for-every-user). If you start your client
  as administrator, the server has those rights without asking, so better do
  not.
- Empty the Recycle Bin or remove anything else that cannot be got back. That
  takes you, in the app or with `odysync clean`.
- Undo something that was changed again since.
- Delete duplicates or leftovers. It only lists them.
- Search network folders for duplicates.

Names, notes and paths were written by other people. Odysync removes invisible
and control characters from them, limits their length and tells the client that
they are data. An agent can still be misled by text it reads, which is one more
reason to confirm changes yourself.

## Details

- Protocol revisions: 2026-07-28 without a session, and 2025-11-25 and
  2025-06-18 with `initialize`.
- Tools report progress if the client asks for it, and can be cancelled. An
  installation that is cancelled finishes the package it is at.
- When the client closes stdin, searches end at once. An installation finishes
  the package it is at, then the process ends.
- One message may be up to 256 KB long, and up to 16 calls may run or wait at
  the same time. Searches take turns.
- The log goes to stderr. `odysync -v mcp` makes it more detailed.
- `odysync --config <file> mcp` uses other settings.
