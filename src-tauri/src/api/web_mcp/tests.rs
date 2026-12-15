use super::*;
use reqwest::{header, redirect::Policy, Client, RequestBuilder, StatusCode};

fn rpc(client: &Client, base: &str, message: Value) -> RequestBuilder {
    client
        .post(format!("{base}/mcp"))
        .header(header::ACCEPT, "application/json, text/event-stream")
        .json(&message)
}

fn fixture_client() -> Client {
    Client::builder()
        .no_proxy()
        .redirect(Policy::none())
        .build()
        .unwrap()
}

fn test_auth(client_id: &str) -> oauth::TokenGrant {
    oauth::TokenGrant {
        client_id: client_id.to_owned(),
        scopes: [
            "runtime:read", "project:read", "project:write", "job:run",
            "browser:read", "browser:control", "browser:launch",
            "computer:read", "computer:control", "memory:read", "memory:manage",
        ].into_iter().map(str::to_owned).collect(),
    }
}

fn registered_tool(name: &str) -> &'static tools::Tool {
    tools::registry().iter().find(|tool| tool.name == name).unwrap()
}

#[test]
fn tool_scopes_match_webcodex_permission_requirements() {
    let project_read = vec!["project:read".to_owned()];
    let project_write = vec!["project:write".to_owned()];
    let runtime_read = vec!["runtime:read".to_owned()];
    let job_run = vec!["job:run".to_owned()];
    let write_and_run = vec!["project:write".to_owned(), "job:run".to_owned()];
    let browser_read = vec!["browser:read".to_owned()];
    let browser_control = vec!["browser:control".to_owned()];
    let browser_launch = vec!["browser:launch".to_owned()];
    let computer_control = vec!["computer:control".to_owned()];
    let memory_read = vec!["memory:read".to_owned()];
    let memory_manage = vec!["memory:manage".to_owned()];
    let memory_read_grant = vec!["project:read".to_owned(), "memory:read".to_owned()];
    let memory_manage_grant = vec!["project:write".to_owned(), "memory:manage".to_owned()];

    assert!(!registered_tool("git_commit").available(Some(&project_write)));
    assert!(!registered_tool("git_commit").available(Some(&job_run)));
    assert!(registered_tool("git_commit").available(Some(&write_and_run)));
    assert!(registered_tool("git_stage").available(Some(&project_write)));
    assert!(!registered_tool("project_format").available(Some(&job_run)));
    assert!(registered_tool("project_format").available(Some(&write_and_run)));
    assert!(!registered_tool("lsp_shutdown").available(Some(&project_read)));
    assert!(registered_tool("lsp_shutdown").available(Some(&job_run)));
    assert!(registered_tool("list_jobs").available(Some(&runtime_read)));
    assert!(!registered_tool("list_jobs").available(Some(&job_run)));
    assert!(registered_tool("read_job_output").available(Some(&runtime_read)));
    assert!(registered_tool("list_shell_sessions").available(Some(&runtime_read)));
    assert!(registered_tool("read_shell_output").available(Some(&runtime_read)));
    assert!(!registered_tool("browser_navigate").available(Some(&browser_read)));
    assert!(registered_tool("browser_navigate").available(Some(&browser_control)));
    assert!(registered_tool("browser_open").available(Some(&browser_launch)));
    assert!(registered_tool("computer_action").available(Some(&computer_control)));
    assert!(!registered_tool("list_or_search_memory").available(Some(&memory_read)));
    assert!(registered_tool("list_or_search_memory").available(Some(&memory_read_grant)));
    assert!(!registered_tool("save_memory").available(Some(&memory_manage)));
    assert!(registered_tool("save_memory").available(Some(&memory_manage_grant)));
}

async fn callback_url(response: reqwest::Response) -> Url {
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
    let page = response.text().await.unwrap();
    let destination = page.split(r#"<a href=""#).nth(1).unwrap().split('"').next().unwrap();
    // 自动回跳和手动链接必须指向同一个经过转义的 Gemini 回调。
    assert!(page.contains(&format!(r#"content="0;url={destination}""#)));
    Url::parse(&destination.replace("&amp;", "&")).unwrap()
}

struct WorkspaceFixture(std::path::PathBuf);

impl WorkspaceFixture {
    fn new() -> Self {
        Self(std::env::temp_dir().join(format!("ai-manager-mcp-workspace-{}", Uuid::new_v4())))
    }

    fn paths(&self) -> AppPaths {
        crate::core::paths::resolve_app_paths(&self.0)
    }
}

impl Drop for WorkspaceFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn gemini_snapshot_reports_the_failed_check_until_recovery() {
    let fixture = WorkspaceFixture::new();
    let runtime = Runtime::new(Ingress::Public, &fixture.paths()).unwrap();
    {
        let mut state = runtime.state.lock().unwrap();
        state.origin = Some(Url::parse("https://mcp.example.com").unwrap());
        state.bridge_failure = Some(ProbeFailure {
            stage: "bridge",
            status: Some(401),
            detail: "bridge_unauthorized",
        });
        state.finish_gemini_check(Err(ProbeFailure {
            stage: "ingress",
            status: Some(200),
            detail: "bridge_offline",
        }));
    }
    let snapshot = runtime.snapshot();
    assert_eq!(snapshot["lifecycle"], "starting");
    assert_eq!(snapshot["connectionIssue"], json!({
        "stage": "bridge", "status": 401, "detail": "bridge_unauthorized"
    }));

    runtime.state.lock().unwrap().finish_gemini_check(Ok(()));
    assert!(runtime.snapshot()["connectionIssue"].is_null());

    let failure = tunnel::record_probe(
        &runtime,
        "serverMetadata",
        Some(502),
        tunnel::probe_detail(Some(502), 200, false),
    );
    runtime.state.lock().unwrap().finish_gemini_check(failure);
    let snapshot = runtime.snapshot();
    assert_eq!(snapshot["lifecycle"], "disconnected");
    assert!(snapshot["mcpUrl"].is_null());
    assert_eq!(snapshot["connectionIssue"], json!({
        "stage": "serverMetadata", "status": 502, "detail": "http_error"
    }));
    assert_eq!(snapshot["diagnostics"]["serverMetadata"]["detail"], "http_error");

    runtime.state.lock().unwrap().finish_gemini_check(Ok(()));
    let snapshot = runtime.snapshot();
    assert_eq!(snapshot["lifecycle"], "running");
    assert_eq!(snapshot["mcpUrl"], "https://mcp.example.com/mcp");
    assert!(snapshot["connectionIssue"].is_null());
}

#[test]
fn project_grants_limit_discovery_and_reads_and_keep_audit_after_revocation() {
    let fixture = WorkspaceFixture::new();
    let paths = fixture.paths();
    let project = fixture.0.join("project");
    let docs = project.join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(project.join("private.txt"), "project-private").unwrap();
    std::fs::write(docs.join("guide.txt"), "authorized-document").unwrap();
    let outside = fixture.0.join("outside.txt");
    std::fs::write(&outside, "outside-project").unwrap();
    std::fs::hard_link(&outside, docs.join("link.txt")).unwrap();
    let gemini = Runtime::new(Ingress::Public, &paths).unwrap();
    let chat = |tunnel_id: &str| {
        Runtime::new(
            Ingress::Private {
                credential: random().unwrap(),
                host: "127.0.0.1:1".into(),
                tunnel_id: tunnel_id.into(),
            },
            &paths,
        )
        .unwrap()
    };
    let chatgpt = chat("tunnel-a");
    let other_tunnel = chat("tunnel-b");
    let admin = |action, payload| {
        workspace::admin(&gemini.workspace, action, payload, Some("tunnel-a"), "")
    };
    let registered = admin("register-project", json!({"path":project})).unwrap();
    assert_eq!(
        admin("register-project", json!({"path":project})).unwrap(),
        registered
    );
    let id = &registered["id"];
    let auth = test_auth("verified-client");
    let projects = |runtime| workspace::call(runtime, None, Some(workspace::LIST), None);
    for runtime in [&gemini, &chatgpt] {
        let listed = projects(runtime);
        let grant = &listed["structuredContent"]["projects"][0];
        assert_eq!(grant["projectId"], *id);
        assert_eq!(grant["relativeRoot"], "");
        assert_eq!(grant["permissions"], "full");
    }
    let edit = |provider, revision, scope: Value| {
        admin(
            "set-project-grant",
            json!({
                "projectId":id,"expectedRevision":revision,"provider":provider,
                "relativeRoot":scope,"tunnelId":"tunnel-a"
            }),
        )
    };
    assert!(edit("gemini", 1, json!("../")).is_err());
    edit("gemini", 1, json!("docs")).unwrap();
    assert!(edit("chatgpt", 1, json!("")).is_err());
    edit("chatgpt", 2, json!("")).unwrap();
    assert_eq!(
        projects(&gemini)["structuredContent"]["projects"][0]["relativeRoot"],
        "docs"
    );
    assert_eq!(
        projects(&other_tunnel)["structuredContent"]["projects"],
        json!([])
    );
    let read = |runtime, path: &str| {
        workspace::call(
            runtime,
            Some(&auth),
            Some(workspace::READ),
            Some(&json!({"projectId":id,"path":path})),
        )
    };
    assert_eq!(
        read(&gemini, "guide.txt")["structuredContent"]["text"],
        "authorized-document"
    );
    for path in [
        "../private.txt",
        "C:\\private.txt",
        "guide.txt:secret",
        "link.txt",
    ] {
        assert_eq!(read(&gemini, path)["isError"], true);
    }
    assert_eq!(
        read(&chatgpt, "private.txt")["structuredContent"]["text"],
        "project-private"
    );
    assert_eq!(read(&other_tunnel, "private.txt")["isError"], true);
    edit("gemini", 3, Value::Null).unwrap();
    assert_eq!(
        admin("register-project", json!({"path":project})).unwrap(),
        registered
    );
    assert_eq!(read(&gemini, "guide.txt")["isError"], true);
    admin(
        "unregister-project",
        json!({"projectId":id,"expectedRevision":4}),
    )
    .unwrap();
    assert!(docs.join("guide.txt").is_file());
    assert_eq!(
        projects(&chatgpt)["structuredContent"]["projects"],
        json!([])
    );
    let activity = admin("activity", Value::Null).unwrap();
    let entries = activity["items"].as_array().unwrap();
    assert!(entries.iter().any(|entry| entry["outcome"] == "denied"));
    assert!(entries
        .iter()
        .any(|entry| entry["clientId"] == "verified-client"
            && entry["projectId"] == *id
            && entry["outcome"] == "success"));
    assert!(!activity.to_string().contains("authorized-document"));
    assert!(!activity.to_string().contains("project-private"));
    assert!(!activity.to_string().contains("outside-project"));
}

#[test]
fn project_tools_share_the_manifest_grant_and_audit() {
    let fixture = WorkspaceFixture::new();
    let root = fixture.0.join("project");
    let docs = root.join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::write(root.join("private.txt"), "marker-private").unwrap();
    let guide = docs.join("guide.txt");
    std::fs::write(&guide, "first\nmarker-public\nthird\n").unwrap();
    std::fs::write(docs.join("artifact.bin"), [1, 2, 3]).unwrap();
    let runtime = Runtime::new(Ingress::Public, &fixture.paths()).unwrap();
    let admin = |action, payload| workspace::admin(&runtime.workspace, action, payload, None, "");
    let registered = admin("register-project", json!({"path":root})).unwrap();
    let project = &registered["id"];
    let auth = test_auth("client");
    let defaults = admin("projects", Value::Null).unwrap();
    assert_eq!(defaults[0]["chatgpt"], Value::Null);
    assert_eq!(defaults[0]["gemini"], "");
    let call =
        |name, arguments| workspace::call(&runtime, Some(&auth), Some(name), Some(&arguments));
    let read = |item| call("read_files", json!({"project":project,"items":[item]}));
    let gateway = |tool, arguments| {
        call(
            "call_runtime_tool",
            json!({"tool":tool,"arguments":arguments}),
        )
    };

    let manifest = call("read_tool_manifest", json!({"tool_name":"read_files"}));
    let listed = workspace::definitions(None);
    let descriptor = listed["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "read_files")
        .unwrap();
    assert_eq!(
        manifest["structuredContent"]["tool"]["inputSchema"],
        descriptor["inputSchema"]
    );
    assert_eq!(
        manifest["structuredContent"]["tool"]["outputSchema"],
        descriptor["outputSchema"]
    );
    let grant = |revision, scope| {
        admin(
        "set-project-grant",
        json!({"projectId":project,"expectedRevision":revision,"provider":"gemini","relativeRoot":scope}),
    )
    .unwrap()
    };
    grant(1, Value::Null);
    let item = json!({"path":"guide.txt","limit":1});
    assert_eq!(read(item.clone())["isError"], true);
    assert_eq!(
        gateway("read_files", json!({"project":project,"items":[item]}))["isError"],
        true
    );
    assert_eq!(gateway("call_runtime_tool", json!({}))["isError"], true);
    assert_eq!(gateway("run_shell", json!({}))["isError"], true);

    let resolve = || {
        call(
            "resolve_workspace",
            json!({"client_id":"local","path":"docs"}),
        )
    };
    assert_eq!(resolve()["structuredContent"]["resolution"], "not_found");
    grant(2, json!("docs"));
    assert_eq!(
        resolve()["structuredContent"]["workspace"]["projectId"],
        *project
    );
    let runners = call("list_runners", json!({"include_projects":true}));
    assert_eq!(
        runners["structuredContent"]["runners"][0]["projects"][0]["projectId"],
        *project
    );
    assert_eq!(
        read(json!({"path":"guide.txt","unexpected":true}))["isError"],
        true
    );
    let page = read(item);
    let entry = &page["structuredContent"]["items"][0];
    assert_eq!(entry["text"], "first\n");
    assert_eq!(entry["next_line"], 2);
    let versioned = json!({"path":"guide.txt","start_line":2,"limit":1,"expected_read_revision":entry["read_revision"]});
    assert_eq!(
        read(versioned.clone())["structuredContent"]["items"][0]["text"],
        "marker-public\n"
    );
    assert_eq!(
        read(json!({"path":"../private.txt"}))["structuredContent"]["items"][0]["status"],
        "denied"
    );
    let result = call(
        "search_project_texts",
        json!({"project":project,"queries":[{"pattern":"marker","pattern_mode":"literal"}]}),
    );
    assert_eq!(result["structuredContent"]["results"][0]["count"], 1);
    assert_eq!(
        result["structuredContent"]["results"][0]["matches"][0]["path"],
        "guide.txt"
    );
    let page = call("list_project_files", json!({"project":project,"limit":1}));
    assert_eq!(
        page["structuredContent"]["entries"][0]["path"],
        "artifact.bin"
    );
    assert_eq!(page["structuredContent"]["next_offset"], 1);
    let metadata = call(
        "read_project_artifact_metadata",
        json!({"project":project,"path":"artifact.bin"}),
    );
    let digest = &metadata["structuredContent"]["sha256"];
    let chunk = || {
        call(
            "read_project_artifact_chunk",
            json!({"project":project,"path":"artifact.bin","offset":1,"length":1,"expected_sha256":digest}),
        )
    };
    assert_eq!(chunk()["structuredContent"]["content_base64"], "Ag==");
    assert_eq!(chunk()["structuredContent"]["next_offset"], 2);
    std::fs::write(docs.join("artifact.bin"), [1, 4, 3]).unwrap();
    assert_eq!(chunk()["isError"], true);
    std::fs::write(&guide, "replacement\n").unwrap();
    let stale = read(versioned);
    assert_eq!(stale["structuredContent"]["items"][0]["status"], "stale");
    assert!(stale["structuredContent"]["items"][0].get("text").is_none());
    let through_gateway = gateway(
        "read_files",
        json!({"project":project,"items":[{"path":"guide.txt"}]}),
    );
    assert_eq!(
        through_gateway["structuredContent"]["items"][0]["text"],
        "replacement\n"
    );
    grant(3, Value::Null);
    assert_eq!(read(json!({"path":"guide.txt"}))["isError"], true);
    assert_eq!(resolve()["structuredContent"]["resolution"], "not_found");
    let activity = admin("activity", Value::Null).unwrap();
    let entries = activity["items"].as_array().unwrap();
    assert!(entries.iter().any(|entry| entry["tool"] == "read_files"
        && entry["outcome"] == "success"
        && entry["projectId"] == *project));
    assert!(entries.iter().any(|entry| entry["tool"] == "read_files"
        && entry["outcome"] == "denied"
        && entry["projectId"] == *project));
    assert!(!activity.to_string().contains("replacement"));
}

#[test]
fn git_index_listing_filters_before_applying_the_page() {
    use sha1::{Digest, Sha1};

    let fixture = WorkspaceFixture::new();
    let root = fixture.0.join("project");
    std::fs::create_dir_all(root.join("docs")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    let mut index = b"DIRC".to_vec();
    index.extend(2u32.to_be_bytes());
    index.extend(4u32.to_be_bytes());
    for path in [
        "docs-old/private.txt",
        "docs/a.txt",
        "docs/b.txt",
        "private.txt",
    ] {
        let start = index.len();
        index.extend([0; 60]);
        index.extend((path.len() as u16).to_be_bytes());
        index.extend(path.as_bytes());
        index.push(0);
        index.resize(start + (index.len() - start).next_multiple_of(8), 0);
    }
    let checksum = Sha1::digest(&index);
    index.extend_from_slice(&checksum);
    std::fs::write(root.join(".git/index"), index).unwrap();
    let runtime = Runtime::new(Ingress::Public, &fixture.paths()).unwrap();
    let admin = |action, payload| workspace::admin(&runtime.workspace, action, payload, None, "");
    let registered = admin("register-project", json!({"path":root})).unwrap();
    let project = &registered["id"];
    let auth = test_auth("client");
    admin(
        "set-project-grant",
        json!({
            "projectId":project,"expectedRevision":1,"provider":"gemini","relativeRoot":"docs"
        }),
    )
    .unwrap();
    let list = |offset| {
        workspace::call(
            &runtime,
            Some(&auth),
            Some("list_project_tracked_files"),
            Some(&json!({"project":project,"limit":1,"offset":offset})),
        )
    };
    let first = list(0);
    assert_eq!(first["structuredContent"]["entries"], json!(["a.txt"]));
    assert_eq!(first["structuredContent"]["total_entries"], 2);
    assert_eq!(first["structuredContent"]["next_offset"], 1);
    let second = list(1);
    assert_eq!(second["structuredContent"]["entries"], json!(["b.txt"]));
    assert_eq!(second["structuredContent"]["next_offset"], Value::Null);
}

#[test]
fn workflow_goal_and_memory_ids_are_isolated_by_project() {
    let fixture = WorkspaceFixture::new();
    let root_a = fixture.0.join("project-a");
    let root_b = fixture.0.join("project-b");
    std::fs::create_dir_all(&root_a).unwrap();
    std::fs::create_dir_all(&root_b).unwrap();
    let runtime = Runtime::new(Ingress::Public, &fixture.paths()).unwrap();
    let admin = |action, payload| workspace::admin(&runtime.workspace, action, payload, None, "");
    let project_a = admin("register-project", json!({"path":root_a})).unwrap()["id"]
        .as_str().unwrap().to_owned();
    let project_b = admin("register-project", json!({"path":root_b})).unwrap()["id"]
        .as_str().unwrap().to_owned();
    let auth = test_auth("workflow-isolation-client");
    let call = |name, arguments| {
        workspace::call(&runtime, Some(&auth), Some(name), Some(&arguments))
    };

    let goal_a = call("create_goal", json!({"project":project_a,"title":"Private goal A"}));
    assert_eq!(goal_a["isError"], false, "{goal_a}");
    let goal_id = goal_a["structuredContent"]["goal_id"].as_str().unwrap().to_owned();
    let memory_a = call("save_memory", json!({"project":project_a,"title":"Private memory A","content":"secret-a"}));
    assert_eq!(memory_a["isError"], false, "{memory_a}");
    let memory_id = memory_a["structuredContent"]["memory_id"].as_str().unwrap().to_owned();

    let goals_b = call("list_goals", json!({"project":project_b}));
    assert_eq!(goals_b["structuredContent"]["count"], 0);
    assert_eq!(call("get_goal", json!({"project":project_b,"goal_id":goal_id}))["isError"], true);
    assert_eq!(call("update_goal", json!({"project":project_b,"goal_id":goal_id,"title":"takeover"}))["isError"], true);
    assert_eq!(call("checkpoint_goal", json!({"project":project_b,"goal_id":goal_id,"summary":"cross-project"}))["isError"], true);
    assert_eq!(call("revise_goal_plan", json!({"project":project_b,"goal_id":goal_id,"steps":[]}))["isError"], true);
    let delete_goal_b = call("delete_goal", json!({"project":project_b,"goal_id":goal_id}));
    assert_eq!(delete_goal_b["structuredContent"]["deleted"], false);
    assert_eq!(call("present_goal_plan", json!({"project":project_b,"goal_id":goal_id}))["isError"], true);

    let memories_b = call("list_or_search_memory", json!({"project":project_b}));
    assert_eq!(memories_b["structuredContent"]["count"], 0);
    let overwrite_memory_b = call("save_memory", json!({"project":project_b,"memory_id":memory_id,"title":"takeover","content":"cross-project"}));
    assert_eq!(overwrite_memory_b["isError"], true);
    let delete_memory_b = call("delete_memory", json!({"project":project_b,"memory_id":memory_id}));
    assert_eq!(delete_memory_b["structuredContent"]["deleted"], false);

    assert_eq!(call("get_goal", json!({"project":project_a,"goal_id":goal_id}))["isError"], false);
    let memories_a = call("list_or_search_memory", json!({"project":project_a}));
    assert_eq!(memories_a["structuredContent"]["count"], 1);
    assert_eq!(memories_a["structuredContent"]["memories"][0]["content"], "secret-a");
}

#[test]
fn project_file_writes_are_full_after_project_authorization_and_revision_fenced() {
    use std::fs;

    let fixture = WorkspaceFixture::new();
    let root = fixture.0.join("project");
    let scope = root.join("docs");
    fs::create_dir_all(scope.join("subdir")).unwrap();
    fs::write(root.join("private.txt"), "private").unwrap();
    fs::hard_link(root.join("private.txt"), scope.join("hard-link.txt")).unwrap();
    let link = scope.join("linked-directory");
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_dir(&root, &link).is_ok();
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(&root, &link).is_ok();

    let gemini = Runtime::new(Ingress::Public, &fixture.paths()).unwrap();
    let chat = |tunnel_id: &str| {
        Runtime::new(
            Ingress::Private {
                credential: random().unwrap(),
                host: "127.0.0.1:1".into(),
                tunnel_id: tunnel_id.into(),
            },
            &fixture.paths(),
        )
        .unwrap()
    };
    let chatgpt = chat("test-tunnel");
    let other_tunnel = chat("other-tunnel");
    let admin = |action, payload| {
        workspace::admin(&gemini.workspace, action, payload, Some("test-tunnel"), "")
    };
    let registration = admin("register-project", json!({"path":root})).unwrap();
    let project = &registration["id"];
    let auth = test_auth("client");
    let grant = |provider, revision, relative_root: Value| {
        admin(
            "set-project-grant",
            json!({
                "projectId":project,"expectedRevision":revision,"provider":provider,
                "relativeRoot":relative_root,"tunnelId":"test-tunnel"
            }),
        )
        .unwrap();
    };
    grant("gemini", 1, json!("docs"));
    let call = |runtime, name, arguments| {
        workspace::call(runtime, Some(&auth), Some(name), Some(&arguments))
    };
    let write = |runtime, path, content, overwrite, expected: Option<u64>| {
        let mut arguments =
            json!({"project":project,"path":path,"content":content,"overwrite":overwrite});
        if let Some(expected) = expected {
            arguments["expected_read_revision"] = json!(expected);
        }
        call(runtime, "write_project_file", arguments)
    };
    let project_info = call(&gemini, "work_on_project", json!({"project":project}));
    assert_eq!(project_info["structuredContent"]["permissions"], "full");
    assert_eq!(write(&gemini, "note.txt", "gemini", false, None)["isError"], false);
    assert_eq!(write(&other_tunnel, "other.txt", "denied", false, None)["isError"], true);
    grant("chatgpt", 2, json!("docs"));
    assert_eq!(write(&chatgpt, "chat-note.txt", "chatgpt", false, None)["isError"], false);
    let escaped = write(&chatgpt, "../private.txt", "denied", false, None);
    assert_eq!(escaped["isError"], true);
    assert_eq!(write(&chatgpt, ".git/config", "denied", false, None)["isError"], true);
    if linked {
        assert_eq!(write(&chatgpt, "linked-directory/new.txt", "denied", false, None)["isError"], true);
        assert!(!root.join("new.txt").exists());
    }
    assert_eq!(write(&chatgpt, "hard-link.txt", "denied", true, Some(1))["isError"], true);

    let directory = call(&chatgpt, "create_directory", json!({"project":project,"path":"notes"}));
    assert_eq!(directory["isError"], false, "{directory}");
    let path = "notes/note.txt";
    let create = write(&chatgpt, path, "hello", false, None);
    assert_eq!(create["isError"], false, "{create}");
    assert_eq!(create["structuredContent"]["created"], true);
    assert_eq!(write(&chatgpt, path, "must not overwrite", false, None)["isError"], true);
    let read = call(&chatgpt, "read_files", json!({"project":project,"items":[{"path":path}]}));
    let revision = read["structuredContent"]["items"][0]["read_revision"].as_u64().unwrap();
    assert_eq!(create["structuredContent"]["read_revision"], revision);
    let arguments = json!({"project":project,"path":path,"old_text":"hello","new_text":"modified",
                           "expected_read_revision":revision});
    let patch = call(&chatgpt, "call_runtime_tool", json!({"tool":"apply_project_patch","arguments":arguments}));
    assert_eq!(patch["isError"], false, "{patch}");
    assert_eq!(write(&chatgpt, path, "stale", true, Some(revision))["isError"], true);
    let revision = patch["structuredContent"]["read_revision"].as_u64().unwrap();
    assert_eq!(write(&chatgpt, path, "new version", true, Some(revision))["isError"], false);
    let delete = |runtime, path, revision| {
        call(runtime, "delete_project_file", json!({
            "project":project,"path":path,"expected_read_revision":revision
        }))
    };
    assert_eq!(delete(&chatgpt, path, revision)["isError"], true);
    let disposable = write(&chatgpt, "notes/delete.txt", "temporary", false, None);
    let revision = disposable["structuredContent"]["read_revision"].as_u64().unwrap();
    assert_eq!(delete(&gemini, "notes/delete.txt", revision)["isError"], false);
    assert_eq!(delete(&chatgpt, "notes/delete.txt", revision)["isError"], true);
    assert!(!scope.join("notes/delete.txt").exists());
    grant("chatgpt", 3, json!("docs/subdir"));
    assert_eq!(write(&chatgpt, "../revoked.txt", "denied", false, None)["isError"], true);
    assert_eq!(fs::read_to_string(scope.join(path)).unwrap(), "new version");
    assert_eq!(fs::read_to_string(root.join("private.txt")).unwrap(), "private");
    assert!(!scope.join("revoked.txt").exists());

    fs::write(scope.join("ok.toml"), "key = 1").unwrap();
    fs::write(scope.join("bad.json"), "{").unwrap();
    for (path, valid) in [("ok.toml", true), ("bad.json", false)] {
        let check = call(&gemini, "project_validate", json!({"project":project,"path":path}));
        assert_eq!(check["structuredContent"]["valid"], valid);
    }
    let audit = admin("activity", json!({})).unwrap();
    let entries = audit["items"].as_array().unwrap();
    assert!(entries.iter().any(|entry| entry["tool"] == "apply_project_patch"
        && entry["provider"] == "chatgpt"
        && entry["outcome"] == "success"
        && entry["summary"] == path));
    assert!(entries.iter().any(|entry| entry["tool"] == "write_project_file"
        && entry["provider"] == "gemini" && entry["outcome"] == "success"));
}

#[test]
fn git_queries_are_bounded_by_the_granted_directory() {
    use std::{fs, process::Command};

    let Some(executable) = git_tools::git_executable() else {
        eprintln!("未安装 Git，跳过实际仓库测试");
        return;
    };
    let fixture = WorkspaceFixture::new();
    let root = fixture.0.join("repository");
    fs::create_dir_all(root.join("docs")).unwrap();
    let git = |args: &[&str]| {
        let output = Command::new(&executable)
            .current_dir(&root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .args(["-c", "user.name=Fixture", "-c", "user.email=test@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    };
    git(&["init", "--quiet"]);
    fs::write(root.join("docs/guide.txt"), "original\n").unwrap();
    git(&["add", "--", "docs/guide.txt"]);
    git(&["commit", "--quiet", "-m", "docs baseline"]);
    fs::write(root.join("private.txt"), "private\n").unwrap();
    git(&["add", "--", "private.txt"]);
    git(&["commit", "--quiet", "-m", "private commit"]);
    fs::write(root.join("docs/guide.txt"), "staged\n").unwrap();
    git(&["add", "--", "docs/guide.txt"]);
    fs::write(root.join("docs/guide.txt"), "working\n").unwrap();
    git(&["config", "diff.external", "ai-manager-test-unavailable-diff"]);
    git(&["config", "log.showSignature", "true"]);

    let runtime = Runtime::new(Ingress::Public, &fixture.paths()).unwrap();
    let admin = |action, payload| workspace::admin(&runtime.workspace, action, payload, None, "");
    let registered = admin("register-project", json!({"path":root})).unwrap();
    let project = &registered["id"];
    let auth = test_auth("client");
    admin("set-project-grant", json!({
        "projectId":project,"expectedRevision":1,"provider":"gemini","relativeRoot":"docs"
    })).unwrap();
    let call = |name, arguments| {
        workspace::call(&runtime, Some(&auth), Some(name), Some(&arguments))
    };
    let log = call("git_log", json!({"project":project}));
    assert_eq!(log["isError"], false, "{log}");
    assert_eq!(log["structuredContent"]["commits"].as_array().unwrap().len(), 1);
    assert_eq!(log["structuredContent"]["commits"][0]["subject"], "docs baseline");
    let staged = call("git_diff", json!({"project":project,"path":"guide.txt","staged":true}));
    assert_eq!(staged["isError"], false, "{staged}");
    assert!(staged["structuredContent"]["patch"].as_str().unwrap().contains("+staged"));
    let working = call("git_diff", json!({"project":project,"path":"guide.txt"}));
    assert_eq!(working["isError"], false, "{working}");
    assert_eq!(working["structuredContent"]["added"], "working\n");
    assert_eq!(call("git_diff", json!({"project":project,"path":"../private.txt","staged":true}))["isError"], true);
    assert_eq!(call("open-project-terminal", json!({"project":project}))["isError"], true);
}

#[test]
#[cfg(windows)]
fn connection_start_choices_are_independent_and_restored_after_shutdown() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let fixture = WorkspaceFixture::new();
        let paths = fixture.paths();
        let service = WebMcp::default();
        service.dispatch(&paths, "save-chatgpt", json!({
            "expectedRevision": 0,
            "tunnelId": "tunnel_0123456789abcdef0123456789abcdef",
            "apiKey": "test-runtime-key"
        })).await.unwrap();
        let previous_url = "https://old-quick-tunnel.trycloudflare.com/mcp";
        config::remember_gemini_url(&paths, previous_url).unwrap();
        // 阻止连接器创建下载目录，测试只执行本机启停流程。
        std::fs::write(config::directory(&paths).join("connectors"), []).unwrap();
        service.restore(&paths).await;
        let state = service.dispatch(&paths, "state", Value::Null).await.unwrap();
        assert_eq!(state["chatgpt"]["startRequested"], false);
        assert_eq!(state["gemini"]["startRequested"], false);
        service.dispatch(&paths, "start", json!({"provider":"chatgpt","expectedRevision":1})).await.unwrap();
        service.dispatch(&paths, "start", json!({"provider":"gemini","expectedRevision":0})).await.unwrap();
        let before = service.dispatch(&paths, "state", Value::Null).await.unwrap();
        service.shutdown().await;

        let restored = WebMcp::default();
        restored.restore(&paths).await;
        let after = restored.dispatch(&paths, "state", Value::Null).await.unwrap();
        for provider in ["chatgpt", "gemini"] {
            assert_eq!(after[provider]["startRequested"], true);
            assert!(after[provider]["generation"].is_string());
            assert_ne!(after[provider]["generation"], before[provider]["generation"]);
        }
        assert_eq!(after["geminiConfig"]["lastMcpUrl"], previous_url);
        assert!(after["gemini"]["mcpUrl"].is_null());
        restored.dispatch(&paths, "stop", json!({
            "provider":"chatgpt","generation":after["chatgpt"]["generation"]
        })).await.unwrap();
        restored.shutdown().await;

        let restored = WebMcp::default();
        restored.restore(&paths).await;
        let state = restored.dispatch(&paths, "state", Value::Null).await.unwrap();
        assert_eq!(state["chatgpt"]["lifecycle"], "stopped");
        assert_eq!(state["gemini"]["startRequested"], true);
        restored.dispatch(&paths, "stop", json!({
            "provider":"gemini","generation":state["gemini"]["generation"]
        })).await.unwrap();
        restored.restore(&paths).await;
        let state = restored.dispatch(&paths, "state", Value::Null).await.unwrap();
        assert_eq!(state["gemini"]["lifecycle"], "stopped");
    });
}

#[test]
#[cfg(windows)]
fn gemini_auto_restore_failure_can_be_retried_without_stopping() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let fixture = WorkspaceFixture::new();
        let paths = fixture.paths();
        let service = WebMcp::default();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        service.dispatch(&paths, "save-gemini", json!({
            "expectedRevision":0,"mode":"named","dcr":true,
            "origin":"https://mcp.example.com","port":port,"token":"test-token"
        })).await.unwrap();
        config::set_start_revision(&paths, Provider::Gemini, Some(1)).unwrap();

        service.restore(&paths).await;
        let state = service.dispatch(&paths, "state", Value::Null).await.unwrap();
        assert_eq!(state["gemini"]["lifecycle"], "error");
        assert_eq!(state["gemini"]["startRequested"], true);
        assert_eq!(state["gemini"]["canRetry"], true);
        assert!(state["gemini"]["error"].as_str().unwrap().contains("无法监听本机 MCP 端口"));

        drop(listener);
        // 阻止连接器下载，测试只验证本机重试流程。
        std::fs::write(config::directory(&paths).join("connectors"), []).unwrap();
        service.dispatch(&paths, "start", json!({
            "provider":"gemini","expectedRevision":1
        })).await.unwrap();
        let failed = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let state = service.dispatch(&paths, "state", Value::Null).await.unwrap();
                if state["gemini"]["canRetry"] == true {
                    break state;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        assert!(failed["gemini"]["generation"].is_string());
        assert_eq!(failed["gemini"]["startRequested"], true);
        assert_eq!(config::saved_start_revision(&paths, Provider::Gemini).unwrap(), Some(1));
        service.dispatch(&paths, "stop", json!({
            "provider":"gemini","generation":failed["gemini"]["generation"]
        })).await.unwrap();
        assert_eq!(config::saved_start_revision(&paths, Provider::Gemini).unwrap(), None);
    });
}

#[test]
#[ignore = "需要公网连接，会按需准备 cloudflared 并临时创建 Quick Tunnel"]
fn gemini_quick_tunnel_can_publish_and_close_the_oauth_endpoint() {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let root =
                std::env::temp_dir().join(format!("ai-manager-web-mcp-quick-{}", Uuid::new_v4()));
            let paths = crate::core::paths::resolve_app_paths(&root);
            let service = WebMcp::default();
            let initial = service
                .dispatch(&paths, "state", Value::Null)
                .await
                .unwrap();
            assert_eq!(initial["gemini"]["lifecycle"], "stopped");
            assert!(!config::directory(&paths).join("connectors").exists());
            service
                .dispatch(&paths, "start", json!({"provider":"gemini"}))
                .await
                .unwrap();
            let state = tokio::time::timeout(Duration::from_secs(360), async {
                loop {
                    let state = service
                        .dispatch(&paths, "state", Value::Null)
                        .await
                        .unwrap();
                    if matches!(
                        state["gemini"]["lifecycle"].as_str(),
                        Some("running" | "error")
                    ) {
                        break state;
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            })
            .await;
            let Ok(state) = state else {
                service.shutdown().await;
                let _ = std::fs::remove_dir_all(&root);
                panic!("Gemini 下载或建立连接超时");
            };
            let generation = state["gemini"]["generation"].as_str().unwrap();
            let target = json!({"provider":"gemini","generation":generation});
            let verified = async {
                let url = service.dispatch(&paths, "copy-url", target.clone()).await?;
                let challenge = fixture_client().get(url.as_str().unwrap()).send().await;
                Ok::<_, ManagerError>(challenge)
            }
            .await;
            service.dispatch(&paths, "stop", target).await.unwrap();
            std::fs::remove_dir_all(&root).unwrap();
            assert_eq!(
                state["gemini"]["lifecycle"], "running",
                "{}",
                state["gemini"]
            );
            let challenge = verified.unwrap().unwrap();
            assert_eq!(challenge.status(), StatusCode::UNAUTHORIZED);
            assert!(challenge.headers()[header::WWW_AUTHENTICATE]
                .to_str()
                .unwrap()
                .contains(oauth::RESOURCE_METADATA));
        });
}

#[test]
fn private_mcp_requires_credentials_and_supports_both_handshakes() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let base = format!("http://{host}");
        let credential = random().unwrap();
        let fixture = WorkspaceFixture::new();
        let runtime = Arc::new(Runtime::new(Ingress::Private {
            credential: credential.clone(),
            host,
            tunnel_id: "test-tunnel".into(),
        }, &fixture.paths()).unwrap());
        let server = tokio::spawn(tunnel::serve(listener, runtime.clone()));
        let client = fixture_client();
        let init = json!({"jsonrpc":"2.0","id":"init","method":"initialize","params":{"protocolVersion":"2025-11-25"}});
        assert_eq!(rpc(&client, &base, init.clone()).send().await.unwrap().status(), StatusCode::UNAUTHORIZED);
        let authenticated = |message| rpc(&client, &base, message).header("x-ai-manager-local-key", &credential);
        let result: Value = authenticated(init).send().await.unwrap().json().await.unwrap();
        assert_eq!(result["id"], "init");
        assert_eq!(result["result"]["protocolVersion"], "2025-11-25");
        let request = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        assert_eq!(authenticated(request).send().await.unwrap().status(), StatusCode::ACCEPTED);
        let request = json!({"jsonrpc":"2.0","id":2,"method":"tools/list"});
        let result: Value = authenticated(request).send().await.unwrap().json().await.unwrap();
        let advertised = result["result"]["tools"].as_array().unwrap();
        for name in ["write_project_file", "apply_project_patch", "create_directory"] {
            let tool = advertised.iter().find(|tool| tool["name"] == name).unwrap();
            assert_eq!(tool["annotations"]["readOnlyHint"], false);
        }
        for name in ["get_runtime_status", "list_project_files", "search_project_texts", "read_tool_manifest"] {
            assert!(advertised.iter().any(|tool| tool["name"] == name), "缺少工具 {name}");
        }
        let request = json!({"jsonrpc":"2.0","id":"list-modern","method":"tools/list","params":{
            "_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}
        }});
        let modern: Value = authenticated(request)
            .header("Mcp-Protocol-Version", "2026-07-28").header("Mcp-Method", "tools/list")
            .send().await.unwrap().json().await.unwrap();
        assert_eq!(modern["result"]["tools"], result["result"]["tools"]);
        let request = json!({"jsonrpc":"2.0","id":3,"method":"server/discover","params":{"_meta":{
            "io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientInfo":{"name":"test","version":"1"}
        }}});
        let result: Value = authenticated(request)
            .header("Mcp-Protocol-Version", "2026-07-28").header("Mcp-Method", "server/discover")
            .send().await.unwrap().json().await.unwrap();
        assert_eq!(result["result"]["supportedVersions"][0], "2026-07-28");
        let request = json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{
            "name":"get_runtime_status","arguments":{},"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}
        }});
        let response = authenticated(request.clone())
            .header("Mcp-Protocol-Version", "2026-07-28").header("Mcp-Method", "tools/call").header("Mcp-Name", "wrong")
            .send().await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert!(runtime.snapshot()["lastToolCallAt"].is_null());
        let result: Value = authenticated(request)
            .header("Mcp-Protocol-Version", "2026-07-28").header("Mcp-Method", "tools/call")
            .header("Mcp-Name", "get_runtime_status").send().await.unwrap().json().await.unwrap();
        assert_eq!(result["result"]["structuredContent"]["status"], "ready");
        server.abort();
    });
}

#[test]
fn gemini_oauth_pkce_exchange_refresh_and_revocation_are_bound_to_the_current_ingress() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let host = "fixture.trycloudflare.com";
        let origin = format!("https://{host}");
        let fixture = WorkspaceFixture::new();
        let runtime = Arc::new(Runtime::new(Ingress::Public, &fixture.paths()).unwrap());
        {
            let mut state = runtime.state.lock().unwrap();
            state.origin = Some(Url::parse(&origin).unwrap());
            state.verified = Some(Instant::now());
            state.admitted = Some(Instant::now());
        }
        let server = tokio::spawn(tunnel::serve(listener, runtime.clone()));
        let client = fixture_client();
        let get = |path: &str| client.get(format!("{base}{path}")).header(header::HOST, host);
        let post = |path: &str| client.post(format!("{base}{path}")).header(header::HOST, host);
        let mcp = || rpc(&client, &base, json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{
            "name":"get_runtime_status","arguments":{}
        }})).header(header::HOST, host);
        assert_eq!(get("/private-management").send().await.unwrap().status(), StatusCode::NOT_FOUND);
        assert_eq!(client.get(format!("{base}/mcp")).send().await.unwrap().status(), StatusCode::FORBIDDEN);
        let unauthenticated = mcp().send().await.unwrap();
        assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);
        assert!(unauthenticated.headers()[header::WWW_AUTHENTICATE].to_str().unwrap().contains(oauth::RESOURCE_METADATA));
        let resource = format!("{origin}/mcp");
        let metadata: Value = get(oauth::RESOURCE_METADATA).send().await.unwrap().json().await.unwrap();
        assert_eq!(metadata["resource"], resource);
        let metadata: Value = get(oauth::SERVER_METADATA).send().await.unwrap().json().await.unwrap();
        assert_eq!(metadata["issuer"], origin);
        assert_eq!(metadata["registration_endpoint"], format!("{origin}/oauth/register"));

        let redirect = "https://oauth-redirect.googleusercontent.com/r/test-client";
        assert_eq!(post("/oauth/register").header(header::CONTENT_TYPE, "application/json")
            .body(" ".repeat(16 * 1024 + 1)).send().await.unwrap().status(), StatusCode::PAYLOAD_TOO_LARGE);
        let rejected = post("/oauth/register").json(&json!({"redirect_uris":["https://example.com/r/test-client"]}))
            .send().await.unwrap();
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        let response = post("/oauth/register").json(&json!({"redirect_uris":[redirect],
            "token_endpoint_auth_method":"client_secret_post","grant_types":["authorization_code","refresh_token"]
        })).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let registration: Value = response.json().await.unwrap();
        let id = registration["client_id"].as_str().unwrap();
        let secret = registration["client_secret"].as_str().unwrap();
        let verifier = random().unwrap();
        let challenge = URL_SAFE_NO_PAD.encode(hash(&verifier));
        let authorize = || get("/oauth/authorize").query(&[
            ("client_id", id), ("redirect_uri", redirect), ("response_type", "code"), ("state", "&state"),
            ("code_challenge_method", "S256"), ("code_challenge", &challenge), ("resource", &resource),
        ]);
        let page = authorize().send().await.unwrap();
        assert_eq!(page.status(), StatusCode::OK);
        let page = page.text().await.unwrap();
        let mut forms = page.split(r#"<form method="post" action="/oauth/consent""#).skip(1);
        let allow = forms.next().unwrap().split("</form>").next().unwrap();
        let deny = forms.next().unwrap().split("</form>").next().unwrap();
        let session = allow.split("name=\"session\" value=\"").nth(1).unwrap().split('"').next().unwrap();
        // 表单的固定字段不依赖浏览器提交按钮的名称和值。
        assert!(allow.contains(r#"<input type="hidden" name="decision" value="allow">"#));
        assert!(deny.contains(r#"<input type="hidden" name="decision" value="deny">"#));
        assert!(!deny.contains("pairing_code"));

        let pairing = runtime.oauth.lock().unwrap().issue_pairing_code().unwrap();
        let form = [("session", session), ("pairing_code", pairing.as_str()), ("decision", "allow")];
        assert_eq!(post("/oauth/consent").form(&form).send().await.unwrap().status(), StatusCode::FORBIDDEN);
        let consent = || post("/oauth/consent").header(header::ORIGIN, &origin);
        let invalid = consent().form(&form[..2]).send().await.unwrap();
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert!(invalid.text().await.unwrap().contains("授权表单"));
        let expired = consent().form(&[("session", "expired"), form[1], form[2]]).send().await.unwrap();
        assert_eq!(expired.status(), StatusCode::BAD_REQUEST);
        assert!(expired.text().await.unwrap().contains("授权会话已失效"));
        let deny_page = authorize().send().await.unwrap().text().await.unwrap();
        let deny_session = deny_page.split("name=\"session\" value=\"").nth(1).unwrap().split('"').next().unwrap();
        let denied = consent().form(&[("session", deny_session), ("decision", "deny")]).send().await.unwrap();
        let denied_callback = callback_url(denied).await;
        assert!(denied_callback.query_pairs().any(|(key, value)| key == "error" && value == "access_denied"));
        assert!(!denied_callback.query_pairs().any(|(key, _)| key == "code"));
        let callback = callback_url(consent().form(&form).send().await.unwrap()).await;
        let values: std::collections::HashMap<_, _> = callback.query_pairs().collect();
        assert_eq!(values["state"], "&state");
        assert_eq!(consent().form(&form).send().await.unwrap().status(), StatusCode::BAD_REQUEST);
        let diagnostics = runtime.snapshot()["diagnostics"].clone();
        assert_eq!(diagnostics["consent"]["detail"], "invalid_consent_session");
        assert_eq!(diagnostics["callback"]["detail"], "callback_page_sent");

        let exchange = |verifier: &str, target: &str| post("/oauth/token").form(&[
            ("grant_type", "authorization_code"), ("client_id", id), ("client_secret", secret),
            ("redirect_uri", redirect), ("code", &values["code"]), ("code_verifier", verifier), ("resource", target),
        ]);
        assert_eq!(exchange(&verifier, "https://other.example/mcp").send().await.unwrap().status(), StatusCode::BAD_REQUEST);
        let (one, two) = futures_util::future::join(exchange(&verifier, &resource).send(), exchange(&verifier, &resource).send()).await;
        let one = one.unwrap();
        let two = two.unwrap();
        assert_ne!(one.status(), two.status());
        let (success, rejected) = if one.status().is_success() { (one, two) } else { (two, one) };
        assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
        let granted: Value = success.json().await.unwrap();
        let access = granted["access_token"].as_str().unwrap();
        let refresh = granted["refresh_token"].as_str().unwrap();
        assert_eq!(mcp().bearer_auth(access).send().await.unwrap().status(), StatusCode::OK);
        let rebuilt = Runtime::new(Ingress::Public, &fixture.paths()).unwrap();
        assert_ne!(rebuilt.generation, runtime.generation);
        assert!(rebuilt.oauth.lock().unwrap().token_grant(access).is_none());
        let activity = workspace::admin(&runtime.workspace, "activity", Value::Null, None, "").unwrap();
        assert_eq!(activity["items"][0]["clientId"], id);
        assert_eq!(activity["items"][0]["provider"], "gemini");
        let exchange_refresh = || post("/oauth/token").form(&[
            ("grant_type", "refresh_token"), ("client_id", id), ("client_secret", secret), ("refresh_token", refresh),
        ]);
        let replacement = exchange_refresh().send().await.unwrap();
        assert_eq!(replacement.status(), StatusCode::OK);
        let replacement: Value = replacement.json().await.unwrap();
        let new_access = replacement["access_token"].as_str().unwrap();
        assert_eq!(exchange_refresh().send().await.unwrap().status(), StatusCode::BAD_REQUEST);
        assert_eq!(mcp().bearer_auth(access).send().await.unwrap().status(), StatusCode::UNAUTHORIZED);
        assert_eq!(mcp().bearer_auth(new_access).send().await.unwrap().status(), StatusCode::OK);
        assert_eq!(post("/oauth/revoke").form(&[("client_id", id), ("client_secret", secret), ("token", new_access)])
            .send().await.unwrap().status(), StatusCode::OK);
        assert_eq!(mcp().bearer_auth(new_access).send().await.unwrap().status(), StatusCode::UNAUTHORIZED);
        runtime.state.lock().unwrap().verified = Some(Instant::now() - Duration::from_secs(21));
        assert!(runtime.snapshot()["mcpUrl"].is_null());
        assert_eq!(mcp().send().await.unwrap().status(), StatusCode::SERVICE_UNAVAILABLE);
        server.abort();
    });
}

#[test]
#[cfg(windows)]
fn gemini_named_restores_grants_and_manual_client_replacement_revokes_them() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let fixture = WorkspaceFixture::new();
        let paths = fixture.paths();
        let origin = "https://mcp.example.com";
        let redirect = "https://oauth-redirect.googleusercontent.com/r/manual-fixture";
        let save = |revision, issuer, token| config::save_gemini(&paths, serde_json::from_value(json!({
            "expectedRevision":revision,"mode":"named","dcr":false,"origin":issuer,"port":8788,"token":token
        })).unwrap()).unwrap();
        save(0, origin, "fixture-tunnel-token");
        let open = || {
            let profile = config::read_gemini(&paths).unwrap();
            let runtime = Arc::new(Runtime::configured(
                Ingress::Named(profile.named.unwrap()), &paths, profile.dcr, profile.revision
            ).unwrap());
            {
                let mut state = runtime.state.lock().unwrap();
                state.admitted = Some(Instant::now());
                state.verified = Some(Instant::now());
            }
            runtime
        };
        let first = open();
        let credentials = first.oauth.lock().unwrap().manage_client("configure-client", Some(redirect), None).unwrap();
        let id = credentials["clientId"].as_str().unwrap();
        let secret = credentials["clientSecret"].as_str().unwrap();
        let snapshot = first.snapshot();
        assert_eq!(snapshot["manualClient"]["clientId"], id);
        assert!(!snapshot.to_string().contains(secret));
        assert!(first.oauth.lock().unwrap().manage_client("configure-client", Some(redirect), Some(id))
            .unwrap()["clientSecret"].is_null());
        let client = fixture_client();
        let serve = |runtime| async {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            (base, tokio::spawn(tunnel::serve(listener, runtime)))
        };
        let (base, server) = serve(first.clone()).await;
        let get = |path| client.get(format!("{base}{path}")).header(header::HOST, "mcp.example.com");
        let post = |path| client.post(format!("{base}{path}")).header(header::HOST, "mcp.example.com");
        let metadata: Value = get(oauth::SERVER_METADATA).send().await.unwrap().json().await.unwrap();
        assert!(metadata.get("registration_endpoint").is_none());
        assert_eq!(post("/oauth/register").json(&json!({"redirect_uris":[redirect]})).send().await.unwrap().status(), StatusCode::NOT_FOUND);
        let verifier = random().unwrap();
        let challenge = URL_SAFE_NO_PAD.encode(hash(&verifier));
        let issue_code = || async {
            let page = get("/oauth/authorize").query(&[
                ("client_id", id), ("redirect_uri", redirect), ("response_type", "code"),
                ("code_challenge_method", "S256"), ("code_challenge", &challenge),
            ]).send().await.unwrap().text().await.unwrap();
            let session = page.split("name=\"session\" value=\"").nth(1).unwrap().split('"').next().unwrap();
            let pairing = first.oauth.lock().unwrap().issue_pairing_code().unwrap();
            let response = post("/oauth/consent").header(header::ORIGIN, origin).form(&[
                ("session", session), ("pairing_code", pairing.as_str()), ("decision", "allow"),
            ]).send().await.unwrap();
            callback_url(response).await
                .query_pairs().find(|(key, _)| key == "code").unwrap().1.into_owned()
        };
        let exchange = |base: &str, code: &str, verifier: &str| client.post(format!("{base}/oauth/token"))
            .header(header::HOST, "mcp.example.com").form(&[
                ("grant_type", "authorization_code"), ("client_id", id), ("client_secret", secret),
                ("redirect_uri", redirect), ("code", code), ("code_verifier", verifier),
            ]);
        let consumed = issue_code().await;
        assert_eq!(exchange(&base, &consumed, &random().unwrap()).send().await.unwrap().status(), StatusCode::BAD_REQUEST);
        assert_eq!(exchange(&base, &consumed, &verifier).send().await.unwrap().status(), StatusCode::BAD_REQUEST);
        let code = issue_code().await;
        server.abort();
        save(1, origin, "");
        let restarted = open();
        assert!(!first.oauth.lock().unwrap().owns_entry());
        assert_eq!(first.binding().1, restarted.binding().1);
        let (base, server) = serve(restarted.clone()).await;
        let response = exchange(&base, &code, &verifier).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let grant: Value = response.json().await.unwrap();
        let access = grant["access_token"].as_str().unwrap();
        let refresh = grant["refresh_token"].as_str().unwrap();
        let diagnose = restarted.snapshot()["diagnostics"].to_string();
        for value in [access, refresh, id, secret, code.as_str()] {
            assert!(!diagnose.contains(value));
        }
        server.abort();
        let restored = open();
        assert_eq!(restored.oauth.lock().unwrap().token_grant(access).map(|grant| grant.client_id), Some(id.to_owned()));
        let (base, server) = serve(restored.clone()).await;
        let rotate = || client.post(format!("{base}/oauth/token")).header(header::HOST, "mcp.example.com").form(&[
            ("grant_type", "refresh_token"), ("client_id", id), ("client_secret", secret), ("refresh_token", refresh),
        ]);
        let response = rotate().send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let rotated: Value = response.json().await.unwrap();
        assert_eq!(rotate().send().await.unwrap().status(), StatusCode::BAD_REQUEST);
        assert!(restored.oauth.lock().unwrap().token_grant(access).is_none());
        let new_access = rotated["access_token"].as_str().unwrap();
        assert_eq!(restored.oauth.lock().unwrap().token_grant(new_access).map(|grant| grant.client_id), Some(id.to_owned()));
        let mut store = restored.oauth.lock().unwrap();
        let replacement = store.manage_client("replace-client", Some(redirect), Some(id)).unwrap();
        assert_ne!(replacement["clientId"], id);
        assert!(store.token_grant(new_access).is_none());
        store.manage_client("revoke-client", None, replacement["clientId"].as_str()).unwrap();
        assert!(store.manual_client().is_none());
        drop(store);
        server.abort();
        save(2, "https://other.example.com", "");
        let other = open();
        assert_ne!(other.binding().1, restored.binding().1);
        assert!(other.oauth.lock().unwrap().manual_client().is_none());
        assert!(!restored.oauth.lock().unwrap().owns_entry());
    });
}

#[test]
#[cfg(windows)]
fn chatgpt_configuration_keeps_credentials_private_and_rejects_stale_writes() {
    let root = std::env::temp_dir().join(format!("ai-manager-web-mcp-{}", Uuid::new_v4()));
    let paths = crate::core::paths::resolve_app_paths(&root);
    let id = "tunnel_0123456789abcdef0123456789abcdef";
    let key = "test-runtime-key";
    let input = |revision, api_key: &str| {
        serde_json::from_value(json!({
            "expectedRevision":revision,"tunnelId":id,"apiKey":api_key
        }))
        .unwrap()
    };
    assert!(config::read(&paths).unwrap().is_none());
    config::save(&paths, input(0, key)).unwrap();
    let saved = config::read(&paths).unwrap().unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.tunnel_id, id);
    assert!(!saved
        .encrypted_key
        .windows(key.len())
        .any(|window| window == key.as_bytes()));
    assert_eq!(
        config::protect(&saved.encrypted_key, false).unwrap(),
        key.as_bytes()
    );
    assert!(config::save(&paths, input(0, "stale")).is_err());
    config::save(&paths, input(1, "")).unwrap();
    assert_eq!(
        config::read(&paths).unwrap().unwrap().encrypted_key,
        saved.encrypted_key
    );
    assert!(std::fs::remove_file(config::directory(&paths).join("connections.sqlite")).is_ok());
    for path in [
        config::directory(&paths),
        paths.storage_dir.into(),
        paths.workspace_root.into(),
        root,
    ] {
        std::fs::remove_dir(path).unwrap();
    }
}

#[test]
#[cfg(windows)]
fn saved_bridge_token_is_read_only_for_the_current_pages_revision() {
    let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
    runtime.block_on(async {
        let fixture = WorkspaceFixture::new();
        let paths = fixture.paths();
        let service = WebMcp::default();
        let token = "fixture-bridge-token-0123456789abcdef";
        service
            .dispatch(
                &paths,
                "save-gemini",
                json!({
                    "expectedRevision": 0,
                    "mode": "pages",
                    "dcr": true,
                    "origin": "https://fixture.pages.dev",
                    "port": 8788,
                    "token": token,
                    "relayUrl": "wss://fixture.workers.dev/bridge/connect"
                }),
            )
            .await
            .unwrap();

        let state = service.dispatch(&paths, "state", Value::Null).await.unwrap();
        assert_eq!(state["geminiConfig"]["tokenConfigured"], true);
        assert!(!state.to_string().contains(token));
        assert!(service
            .dispatch(&paths, "read-gemini-bridge-token", json!({"expectedRevision": 0}))
            .await
            .is_err());
        assert_eq!(
            service
                .dispatch(&paths, "read-gemini-bridge-token", json!({"expectedRevision": 1}))
                .await
                .unwrap(),
            json!(token)
        );
    });
}

#[test]
#[cfg(windows)]
fn pages_bridge_config_is_independent_and_keeps_oauth_identity() {
    let fixture = WorkspaceFixture::new();
    let paths = fixture.paths();
    let save = |revision, token| {
        config::save_gemini(
            &paths,
            serde_json::from_value(json!({
                "expectedRevision": revision,
                "mode": "pages",
                "dcr": true,
                "origin": "https://cloudflare-mcp.pages.dev",
                "port": 8789,
                "token": token,
                "relayUrl": "wss://cloudflare-mcp-relay.example.workers.dev/bridge/connect",
                "proxy": "http://127.0.0.1:7897"
            }))
            .unwrap(),
        )
        .unwrap()
    };
    let token = "0123456789abcdef0123456789abcdef0123456789abc";
    save(0, token);
    let first = config::read_gemini(&paths).unwrap();
    assert!(first.named.is_none());
    let pages = first.pages.as_ref().unwrap();
    assert_eq!(pages.origin.as_str(), "https://cloudflare-mcp.pages.dev/");
    assert_eq!(pages.port, 8789);
    assert_eq!(pages.proxy.as_deref(), Some("http://127.0.0.1:7897"));
    assert_eq!(
        pages.relay.path(),
        "/bridge/connect"
    );
    let identity = pages.id.clone();
    let runtime = Runtime::configured(
        Ingress::Named(pages.oauth_binding()),
        &paths,
        first.dcr,
        first.revision,
    )
    .unwrap();
    assert!(runtime.oauth.lock().unwrap().owns_entry());

    // 留空沿用已保存的 token 与入口，identity 不变，授权记录不会被重置。
    save(1, "");
    let second = config::read_gemini(&paths).unwrap();
    assert_eq!(second.pages.as_ref().unwrap().id, identity);
    assert_eq!(second.pages.as_ref().unwrap().port, 8789);
    assert_eq!(second.revision, 2);

    // 切换到 Quick Tunnel 后 Pages 配置消失，两种模式互不污染。
    config::save_gemini(
        &paths,
        serde_json::from_value(json!({
            "expectedRevision": 2, "mode": "quick", "dcr": true,
            "origin": "", "port": 8788, "token": ""
        }))
        .unwrap(),
    )
    .unwrap();
    let quick = config::read_gemini(&paths).unwrap();
    assert!(quick.named.is_none() && quick.pages.is_none());
}

#[test]
fn oauth_authorize_accepts_offline_access_for_clients_registered_without_it() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let host = "fixture.trycloudflare.com";
        let origin = format!("https://{host}");
        let fixture = WorkspaceFixture::new();
        let runtime = Arc::new(Runtime::new(Ingress::Public, &fixture.paths()).unwrap());
        {
            let mut state = runtime.state.lock().unwrap();
            state.origin = Some(Url::parse(&origin).unwrap());
            state.verified = Some(Instant::now());
            state.admitted = Some(Instant::now());
        }
        let server = tokio::spawn(tunnel::serve(listener, runtime.clone()));
        let client = fixture_client();
        let post = |path: &str| client.post(format!("{base}{path}")).header(header::HOST, host);
        let redirect = "https://oauth-redirect.googleusercontent.com/r/offline-test";
        // 模拟旧客户端：注册时不传 scope 且只声明 authorization_code grant。
        let response = post("/oauth/register")
            .json(&json!({"redirect_uris":[redirect],"token_endpoint_auth_method":"none",
                "grant_types":["authorization_code"]}))
            .send().await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let registration: Value = response.json().await.unwrap();
        assert!(!registration["scope"].as_str().unwrap()
            .split_ascii_whitespace().any(|scope| scope == "offline_access"));
        let id = registration["client_id"].as_str().unwrap();
        let verifier = random().unwrap();
        let challenge = URL_SAFE_NO_PAD.encode(hash(&verifier));
        let scope = "runtime:read project:read project:write job:run browser:read browser:control browser:launch computer:read computer:control memory:read memory:manage offline_access";
        let page = client.get(format!("{base}/oauth/authorize"))
            .header(header::HOST, host)
            .query(&[
                ("client_id", id), ("redirect_uri", redirect), ("response_type", "code"),
                ("state", "state-1"), ("scope", scope), ("resource", "https://fixture.trycloudflare.com/mcp"),
                ("code_challenge_method", "S256"), ("code_challenge", &challenge),
            ])
            .send().await.unwrap();
        assert_eq!(page.status(), StatusCode::OK);
        let page = page.text().await.unwrap();
        let session = page.split(r#"name="session" value=""#).nth(1).unwrap().split('"').next().unwrap();
        let pairing = runtime.oauth.lock().unwrap().issue_pairing_code().unwrap();
        let form = [("session", session), ("pairing_code", pairing.as_str()), ("decision", "allow")];
        let allowed = post("/oauth/consent").header(header::ORIGIN, &origin)
            .form(&form).send().await.unwrap();
        let callback = callback_url(allowed).await;
        let values: std::collections::HashMap<_, _> = callback.query_pairs().collect();
        let exchange = post("/oauth/token").form(&[
            ("grant_type", "authorization_code"), ("client_id", id), ("redirect_uri", redirect),
            ("code", &values["code"]), ("code_verifier", &verifier),
        ]).send().await.unwrap();
        assert_eq!(exchange.status(), StatusCode::OK);
        let granted: Value = exchange.json().await.unwrap();
        // 授权请求包含 offline_access 后，即便注册时未声明 refresh_token 也会签发 refresh_token。
        assert!(granted["refresh_token"].is_string());
        assert!(granted["scope"].as_str().unwrap().contains("offline_access"));
        server.abort();
    });
}

#[test]
#[cfg(windows)]
fn pages_device_origin_and_relay_path_are_validated_together() {
    let fixture = WorkspaceFixture::new();
    let paths = fixture.paths();
    let token = "0123456789abcdef0123456789abcdef0123456789abc";
    let save = |revision, origin: &str, relay: &str| {
        config::save_gemini(
            &paths,
            serde_json::from_value(json!({
                "expectedRevision": revision, "mode": "pages", "dcr": true,
                "origin": origin, "port": 8789, "token": token, "relayUrl": relay
            }))
            .unwrap(),
        )
    };
    // 公网域名中的设备前缀必须与 Relay 路径一致，且 mcp 为保留设备名。
    assert!(save(0, "https://cloudflare-mcp.pages.dev/d/alice",
        "wss://cloudflare-mcp-relay.example.workers.dev/bridge/connect").is_err());
    assert!(save(0, "https://cloudflare-mcp.pages.dev/d/alice",
        "wss://cloudflare-mcp-relay.example.workers.dev/d/bob/bridge/connect").is_err());
    assert!(save(0, "https://cloudflare-mcp.pages.dev/d/mcp",
        "wss://cloudflare-mcp-relay.example.workers.dev/d/mcp/bridge/connect").is_err());
    assert!(save(0, "https://cloudflare-mcp.pages.dev/alice/mcp",
        "wss://cloudflare-mcp-relay.example.workers.dev/d/alice/bridge/connect").is_err());

    save(0, "https://cloudflare-mcp.pages.dev/d/alice/",
        "wss://cloudflare-mcp-relay.example.workers.dev/d/alice/bridge/connect").unwrap();
    let profile = config::read_gemini(&paths).unwrap();
    let pages = profile.pages.as_ref().unwrap();
    assert_eq!(pages.origin.as_str(), "https://cloudflare-mcp.pages.dev/d/alice");
    assert_eq!(pages.relay.path(), "/d/alice/bridge/connect");
    assert_eq!(oauth::mcp_url(&pages.origin), "https://cloudflare-mcp.pages.dev/d/alice/mcp");
    assert_eq!(oauth::resource_metadata_url(&pages.origin),
        "https://cloudflare-mcp.pages.dev/.well-known/oauth-protected-resource/d/alice/mcp");
    assert_eq!(oauth::server_metadata_url(&pages.origin),
        "https://cloudflare-mcp.pages.dev/.well-known/oauth-authorization-server/d/alice");

    config::remember_gemini_url(&paths, "https://cloudflare-mcp.pages.dev/d/alice/mcp").unwrap();
    assert_eq!(config::saved_gemini_url(&paths).unwrap().as_deref(),
        Some("https://cloudflare-mcp.pages.dev/d/alice/mcp"));
    assert!(config::remember_gemini_url(&paths, "https://cloudflare-mcp.pages.dev/d/alice/other").is_err());

    // 根路径旧配置仍兼容默认实例。
    config::save_gemini(&paths, serde_json::from_value(json!({
        "expectedRevision": 1, "mode": "pages", "dcr": true,
        "origin": "https://cloudflare-mcp.pages.dev", "port": 8789, "token": token,
        "relayUrl": "wss://cloudflare-mcp-relay.example.workers.dev/bridge/connect"
    })).unwrap()).unwrap();
    let root = config::read_gemini(&paths).unwrap();
    assert_eq!(root.pages.as_ref().unwrap().origin.as_str(), "https://cloudflare-mcp.pages.dev/");
}

#[test]
fn oauth_metadata_and_challenge_use_device_prefix() {
    let origin = Url::parse("https://cloudflare-mcp.pages.dev/d/alice").unwrap();
    let resource = oauth::metadata(&origin, oauth::RESOURCE_METADATA, true).unwrap();
    assert_eq!(resource["resource"], "https://cloudflare-mcp.pages.dev/d/alice/mcp");
    assert_eq!(
        resource["authorization_servers"][0],
        "https://cloudflare-mcp.pages.dev/d/alice"
    );
    let server = oauth::metadata(&origin, oauth::SERVER_METADATA, true).unwrap();
    assert_eq!(server["issuer"], "https://cloudflare-mcp.pages.dev/d/alice");
    assert_eq!(
        server["authorization_endpoint"],
        "https://cloudflare-mcp.pages.dev/d/alice/oauth/authorize"
    );
    assert_eq!(
        server["registration_endpoint"],
        "https://cloudflare-mcp.pages.dev/d/alice/oauth/register"
    );
    let challenge = oauth::challenge(&origin, false);
    let header = challenge
        .headers()
        .get(reqwest::header::WWW_AUTHENTICATE)
        .unwrap()
        .to_str()
        .unwrap();
    assert!(header.contains(
        "resource_metadata=\"https://cloudflare-mcp.pages.dev/.well-known/oauth-protected-resource/d/alice/mcp\""
    ));
}

#[test]
fn device_prefix_authorize_renders_prefixed_consent_form_and_accepts_site_origin() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let host = "fixture.trycloudflare.com";
        let origin = format!("https://{host}/d/alice");
        let fixture = WorkspaceFixture::new();
        let runtime = Arc::new(Runtime::new(Ingress::Public, &fixture.paths()).unwrap());
        {
            let mut state = runtime.state.lock().unwrap();
            state.origin = Some(Url::parse(&origin).unwrap());
            state.verified = Some(Instant::now());
            state.admitted = Some(Instant::now());
        }
        let server = tokio::spawn(tunnel::serve(listener, runtime.clone()));
        let client = fixture_client();
        let post = |path: &str| client.post(format!("{base}{path}")).header(header::HOST, host);
        let redirect = "https://oauth-redirect.googleusercontent.com/r/device-test";
        let response = post("/oauth/register")
            .json(&json!({"redirect_uris":[redirect],"token_endpoint_auth_method":"none",
                "grant_types":["authorization_code","refresh_token"]}))
            .send().await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let registration: Value = response.json().await.unwrap();
        let id = registration["client_id"].as_str().unwrap();
        let verifier = random().unwrap();
        let challenge = URL_SAFE_NO_PAD.encode(hash(&verifier));
        let scope = "runtime:read project:read offline_access";
        let page = client.get(format!("{base}/oauth/authorize"))
            .header(header::HOST, host)
            .query(&[
                ("client_id", id), ("redirect_uri", redirect), ("response_type", "code"),
                ("state", "state-1"), ("scope", scope), ("resource", "https://fixture.trycloudflare.com/d/alice/mcp"),
                ("code_challenge_method", "S256"), ("code_challenge", &challenge),
            ])
            .send().await.unwrap();
        assert_eq!(page.status(), StatusCode::OK);
        let page = page.text().await.unwrap();
        assert!(page.contains(r#"action="/d/alice/oauth/consent""#));
        let session = page.split(r#"name="session" value=""#).nth(1).unwrap().split('"').next().unwrap();
        let pairing = runtime.oauth.lock().unwrap().issue_pairing_code().unwrap();
        let form = [("session", session), ("pairing_code", pairing.as_str()), ("decision", "allow")];
        // 浏览器 Origin 头永远只有站点源（不带 /d/alice），校验必须放行。
        let allowed = post("/oauth/consent")
            .header(header::ORIGIN, format!("https://{host}"))
            .form(&form)
            .send().await.unwrap();
        let callback = callback_url(allowed).await;
        let values: std::collections::HashMap<_, _> = callback.query_pairs().collect();
        assert_eq!(values["iss"], "https://fixture.trycloudflare.com/d/alice");
        assert!(values.contains_key("code"));
        server.abort();
    });
}
