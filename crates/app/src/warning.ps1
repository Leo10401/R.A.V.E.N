$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$u = [Windows.Automation.AutomationElement]
$root = $u::FromHandle([IntPtr]::new([long]$env:VOICE_WINDOW))
$scope = [Windows.Automation.TreeScope]::Descendants
$buttons = $root.FindAll($scope,[Windows.Automation.PropertyCondition]::new($u::ControlTypeProperty,[Windows.Automation.ControlType]::Button))
$warning = $root.Current.ClassName -eq '#32770'
foreach ($button in $buttons) {
    $b = $button.Current
    if (!$b.IsOffscreen -and $b.Name -match '^(Close all( tabs)?|Discard( changes)?|Leave site|Don.t save|Delete permanently|Allow access)$') {
        $warning = $true
        break
    }
}
if ($warning) { [Console]::Write('warning') } else { [Console]::Write('clear') }
