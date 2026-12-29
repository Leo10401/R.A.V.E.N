$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$u = [Windows.Automation.AutomationElement]
$bar = $u::RootElement.FindFirst([Windows.Automation.TreeScope]::Children,[Windows.Automation.PropertyCondition]::new($u::ClassNameProperty,'Shell_TrayWnd'))
$buttons = $bar.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.PropertyCondition]::new($u::ClassNameProperty,'Taskbar.TaskListButtonAutomationPeer'))
foreach ($button in $buttons) {
    $item = $button.Current
    $rect = $item.BoundingRectangle
    if ($item.IsOffscreen -or $rect.IsEmpty -or !$item.IsEnabled) { continue }
    $label = $item.Name -replace '\s+-\s+\d+ running windows?.*$',''
    $x = [int][Math]::Round($rect.X + $rect.Width / 2)
    $y = [int][Math]::Round($rect.Y + $rect.Height / 2)
    "$x`t$y`t$label"
}
