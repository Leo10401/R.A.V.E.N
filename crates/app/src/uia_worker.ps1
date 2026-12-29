$ErrorActionPreference = 'Stop'
[Console]::InputEncoding = [Text.UTF8Encoding]::new($false)
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes

$u = [Windows.Automation.AutomationElement]
$scope = [Windows.Automation.TreeScope]::Descendants
$types = @('Button','CheckBox','RadioButton','Hyperlink','TabItem','ListItem','MenuItem','ComboBox','TreeItem','Edit','SplitButton')
$blankCaptureTypes = @('Button','SplitButton','MenuItem','Hyperlink','CheckBox','RadioButton','TabItem','Edit','ComboBox')
$filter = [Windows.Automation.Condition]::TrueCondition

$cache = [Windows.Automation.CacheRequest]::new()
foreach ($field in 'Name','AutomationId','ClassName','BoundingRectangle','IsOffscreen','IsEnabled','IsPassword','HasKeyboardFocus','ControlType') {
    $property = $field + 'Property'
    $cache.Add($u::$property)
}

while ($true) {
    $line = [Console]::In.ReadLine()
    if ($null -eq $line) { break }
    $trimmed = $line.Trim()
    if (!$trimmed) { continue }
    $parts = $trimmed -split "`t", 2
    if ($parts.Count -lt 2) { continue }
    $reqId = $parts[0]
    $arg = $parts[1]
    if ($arg -eq 'PING') {
        [Console]::Out.WriteLine("$reqId`tPONG")
        [Console]::Out.Flush()
        continue
    }

    try {
        $hwndVal = [long]$arg
        if ($hwndVal -eq 0) {
            [Console]::Out.WriteLine("$reqId`tERROR")
            [Console]::Out.Flush()
            continue
        }
        $root = $u::FromHandle([IntPtr]::new($hwndVal))
        if ($null -eq $root) {
            [Console]::Out.WriteLine("$reqId`tERROR")
            [Console]::Out.Flush()
            continue
        }
        $cache.Push()
        try {
            $items = $root.FindAll($scope, $filter)
        } finally {
            $cache.Pop()
        }
        $rootCls = [string]$root.Current.ClassName
        $warning = ($rootCls -eq '#32770')
        $list = [System.Collections.Generic.List[object]]::new()
        $blankCount = 0
        foreach ($item in $items) {
            $c = $item.Cached
            $progName = [string]$c.ControlType.ProgrammaticName
            $shortKind = $progName.Split('.')[-1]
            $cls = [string]$c.ClassName
            $win32Interactive = ($cls -match 'BUTTON|EDIT|COMBOBOX|LISTBOX|RICHEDIT|SYSLISTVIEW|SYSTREEVIEW|TABCONTROL')
            if ($shortKind -notin $types -and !$win32Interactive) { continue }
            if ($c.IsOffscreen -or !$c.IsEnabled -or $c.IsPassword) { continue }
            $r = $c.BoundingRectangle
            if ($r.IsEmpty -or $r.Width -lt 2 -or $r.Height -lt 2) { continue }
            $label = ([string]$c.Name).Trim()
            if ($label.Length -gt 160) { continue }
            if ($label -match '^(Close all( tabs)?|Discard( changes)?|Leave site|Don.t save|Delete permanently|Allow access)$') {
                $warning = $true
            }
            $aid = ([string]$c.AutomationId).Trim()
            if ($aid.Length -gt 96) { $aid = $aid.Substring(0, 96) }
            $cleanCls = $cls.Trim()
            if ($cleanCls.Length -gt 64) { $cleanCls = $cleanCls.Substring(0, 64) }
            if (!$label) {
                if ($shortKind -notin $blankCaptureTypes -and !$win32Interactive) { continue }
                if ($r.Width -lt 6 -or $r.Height -lt 6) { continue }
                $blankCount++
                if ($blankCount -gt 48) { continue }
            }
            $list.Add([pscustomobject]@{
                name  = $label
                kind  = $progName
                aid   = $aid
                cls   = $cleanCls
                x     = [int]($r.X + $r.Width / 2)
                y     = [int]($r.Y + $r.Height / 2)
                w     = [int][Math]::Max(2, [Math]::Round($r.Width))
                h     = [int][Math]::Max(2, [Math]::Round($r.Height))
                focus = [bool]$c.HasKeyboardFocus
            })
            if ($list.Count -ge 220) { break }
        }
        $json = ConvertTo-Json -Compress -Depth 4 -InputObject @{
            warning  = $warning
            controls = @($list)
        }
        [Console]::Out.WriteLine("$reqId`t$json")
        [Console]::Out.Flush()
    } catch {
        [Console]::Out.WriteLine("$reqId`tERROR")
        [Console]::Out.Flush()
    }
}
