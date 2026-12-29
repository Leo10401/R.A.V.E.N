use voice_os_controllers::primary_physical_size;

pub fn hits_bar(kind: &str, x: Option<f32>, y: Option<f32>) -> bool {
    let (Some(x), Some(y)) = (x,y) else { return false };
    if !matches!(kind, "click" | "right_click" | "double_click") { return false; }
    #[cfg(windows)]
    {
        #[link(name="user32")]
        extern "system" {
            fn FindWindowW(class: *const u16, title: *const u16) -> isize;
            fn GetWindowRect(hwnd: isize, rect: *mut [i32;4]) -> i32;
        }
        let class: Vec<_> = "Shell_TrayWnd\0".encode_utf16().collect();
        let mut r = [0;4];
        unsafe {
            let bar = FindWindowW(class.as_ptr(), std::ptr::null());
            if bar != 0 && GetWindowRect(bar, &mut r) != 0 {
                let (w,h) = primary_physical_size();
                let px = (x*w as f32).round() as i32;
                let py = (y*h as f32).round() as i32;
                return (r[0]..r[2]).contains(&px) && (r[1]..r[3]).contains(&py);
            }
        }
    }
    y >= 0.94
}

fn words(s: &str) -> String {
    let tokens: Vec<_> = s.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect();
    format!(" {} ", tokens.join(" ").to_lowercase())
}

pub fn requested_app(raw: &str) -> Option<String> {
    let normalized = words(raw).replace("task bar", "taskbar");
    let mut s = normalized.trim();
    for prefix in ["can you ", "could you ", "please ", "use the mouse to ", "use mouse to ", "control to "] {
        s = s.strip_prefix(prefix).unwrap_or(s);
    }
    let rest = ["open ", "click on ", "click ", "go to ", "switch to ", "launch "]
        .iter().find_map(|prefix| s.strip_prefix(prefix))?;
    let rest = rest.strip_prefix("the ").unwrap_or(rest);
    let explicit = [" from the taskbar", " from taskbar", " on the taskbar", " on taskbar",
        " in the taskbar", " in taskbar", " which is in task word", " which is in taskbar"]
        .iter().find_map(|suffix| rest.strip_suffix(suffix));
    let name = explicit.unwrap_or(rest);
    let name = name.strip_suffix(" icon").unwrap_or(name);
    if name.is_empty() || name.split_whitespace().any(|w| matches!(w,"and"|"then"|"or"|"not")) { return None; }
    if explicit.is_none() && !(matches!(name, "file explorer"|"windows explorer"|"explorer")
        && (s.starts_with("click ") || s.starts_with("go to ") || normalized.contains(" mouse "))) { return None; }
    Some(match name {
        "explorer"|"windows explorer" => "file explorer",
        "vs code" => "visual studio code",
        _ => name,
    }.into())
}

#[test]
fn spoken_taskbar_routes() {
    for s in ["Open File Explorer from Taskbar.", "Can you use mouse to control, to go to File Explorer?",
        "Click File Explorer, which is in Task Word.", "Please click the File Explorer icon on the task bar"] {
        assert_eq!(requested_app(s).as_deref(),Some("file explorer"));
    }
    for s in ["Yeah.", "Don't click File Explorer", "open file explorer and close the tab", "Can you access my mouse?"] {
        assert_eq!(requested_app(s),None);
    }
    assert_eq!(choose("file explorer","432\t1050\tFile Explorer"),Some((432,1050)));
}

fn choose(goal: &str, rows: &str) -> Option<(i32,i32)> {
    let goal = words(goal);
    let mut found = None;
    for row in rows.lines() {
        let mut fields = row.splitn(3, '\t');
        let x = fields.next()?.parse().ok()?;
        let y = fields.next()?.parse().ok()?;
        let name = words(fields.next()?);
        if !name.trim().is_empty() && goal.contains(&name) {
            if found.is_some() { return None; }
            found = Some((x,y));
        }
    }
    found
}

pub fn resolve(goal: &str) -> Option<(f32,f32)> {
    lookup(goal,false)
}

pub fn resolve_exact(goal: &str) -> Option<(f32,f32)> {
    lookup(goal,true)
}

fn lookup(goal: &str, exact: bool) -> Option<(f32,f32)> {
    #[cfg(not(windows))]
    { let _ = goal; None }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let result = std::process::Command::new("powershell.exe")
            .args(["-NoProfile","-NonInteractive","-Command",include_str!("taskbar.ps1")])
            .creation_flags(0x08000000).output().ok()?;
        if !result.status.success() { return None; }
        let rows = std::str::from_utf8(&result.stdout).ok()?;
        let filtered = rows.lines().filter(|row| !exact || row.splitn(3,'\t').nth(2)
            .is_some_and(|label| words(label)==words(goal))).collect::<Vec<_>>().join("\n");
        let (x,y) = choose(goal, &filtered)?;
        let (w,h) = primary_physical_size();
        let (nx,ny) = (x as f32 / w as f32,y as f32 / h as f32);
        if !(0..w as i32).contains(&x) || !(0..h as i32).contains(&y)
            || !hits_bar("click",Some(nx),Some(ny)) { return None; }
        Some((nx,ny))
    }
}

#[test]
fn taskbar_requires_explicit_unique_name() {
    let rows = "487\t1050\tBrave\n542\t1050\tAntigravity";
    assert_eq!(choose("Click the Brave browser icon.",rows),Some((487,1050)));
    assert_eq!(choose("First screen.",rows),None);
    assert_eq!(choose("Brave and Antigravity",rows),None);
    assert_eq!(choose("Bravery",rows),None);
}
