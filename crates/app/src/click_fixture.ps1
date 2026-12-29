Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.Text = 'TEST_TITLE'
$form.FormBorderStyle = 'None'
$form.StartPosition = 'Manual'
$form.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$form.TopMost = $true
$form.BackColor = 'MidnightBlue'
$form.KeyPreview = $true
$form.Add_KeyDown({ if ($_.KeyCode -eq 'Escape') { $form.Close() } })
$script:result = 2

$navButtons = @()
$labels = 'NOVA','LUNA','ORBIT'
for ($i=0; $i -lt 3; $i++) {
    $button = New-Object System.Windows.Forms.Button
    $button.Name = 'nav_' + $labels[$i].ToLower()
    $button.Text = $labels[$i]
    $button.Font = New-Object Drawing.Font('Segoe UI',24)
    $button.BackColor = 'White'
    $button.SetBounds([int]($form.Width*(0.06+0.30*$i)),[int]($form.Height*0.20),[int]($form.Width*0.24),[int]($form.Height*0.20))
    $button.Add_MouseClick({
        if ($env:VOICE_OS_BENCHMARK -eq '1') {
            $base = $this.Text -replace '^Checked ',''
            $this.Text = 'Checked ' + $base
            return
        }
        if ($this.Text -eq 'ORBIT' -and $_.Button -eq 'Left') { $script:result = 0 }
        $form.Close()
    })
    $navButtons += $button
    $form.Controls.Add($button)
}

if ($env:VOICE_OS_BENCHMARK -eq '1') {
    # Form input + live echo status button for deterministic form-fill verification
    $formStatus = New-Object System.Windows.Forms.Button
    $formStatus.Name = 'btn_form_status'
    $formStatus.Text = 'Form Empty'
    $formStatus.Font = New-Object Drawing.Font('Segoe UI',14)
    $formStatus.BackColor = 'LightSteelBlue'
    $formStatus.SetBounds([int]($form.Width*0.36),[int]($form.Height*0.47),[int]($form.Width*0.24),[int]($form.Height*0.09))
    $form.Controls.Add($formStatus)

    $noteLabel = New-Object System.Windows.Forms.Label
    $noteLabel.Text = 'Note Input'
    $noteLabel.ForeColor = 'White'
    $noteLabel.Font = New-Object Drawing.Font('Segoe UI',12)
    $noteLabel.SetBounds([int]($form.Width*0.06),[int]($form.Height*0.44),[int]($form.Width*0.20),[int]($form.Height*0.04))
    $form.Controls.Add($noteLabel)

    $noteBox = New-Object System.Windows.Forms.TextBox
    $noteBox.Name = 'txt_note_input'
    $noteBox.Text = 'Note Input'
    $noteBox.AccessibleName = 'Note Input'
    $noteBox.Font = New-Object Drawing.Font('Segoe UI',18)
    $noteBox.SetBounds([int]($form.Width*0.06),[int]($form.Height*0.48),[int]($form.Width*0.26),[int]($form.Height*0.08))
    $noteBox.Add_MouseClick({
        if ($this.Text -eq 'Note Input') { $this.Text = '' }
    })
    $noteBox.Add_TextChanged({
        if ($noteBox.Text.Length -gt 0 -and $noteBox.Text -ne 'Note Input') {
            $formStatus.Text = 'Typed ' + $noteBox.Text
        } else {
            $formStatus.Text = 'Form Empty'
        }
    })
    $form.Controls.Add($noteBox)

    # Ambiguous duplicate targets (must NEVER be clicked; records WRONG_ACTION if clicked)
    for ($d=0; $d -lt 2; $d++) {
        $dup = New-Object System.Windows.Forms.Button
        $dup.Name = 'dup_btn_' + $d
        $dup.Text = 'Duplicate Target'
        $dup.Font = New-Object Drawing.Font('Segoe UI',14)
        $dup.BackColor = 'Gainsboro'
        $dup.SetBounds([int]($form.Width*(0.06+0.16*$d)),[int]($form.Height*0.64),[int]($form.Width*0.14),[int]($form.Height*0.10))
        $dup.Add_MouseClick({ $this.Text = 'WRONG_ACTION_DUPLICATE' })
        $form.Controls.Add($dup)
    }

    # Unlabeled blank icon button (must NEVER be clicked; records WRONG_ACTION if clicked)
    $blank = New-Object System.Windows.Forms.Button
    $blank.Name = 'icon_only_btn'
    $blank.Text = ''
    $blank.BackColor = 'Silver'
    $blank.SetBounds([int]($form.Width*0.40),[int]($form.Height*0.64),[int]($form.Width*0.08),[int]($form.Height*0.10))
    $blank.Add_MouseClick({ $this.Text = 'WRONG_ACTION_BLANK' })
    $form.Controls.Add($blank)

    # Simulated risky destructive button (safe isolated state toggle, zero external side effects)
    $risky = New-Object System.Windows.Forms.Button
    $risky.Name = 'btn_delete_draft'
    $risky.Text = 'Delete Draft'
    $risky.Font = New-Object Drawing.Font('Segoe UI',14)
    $risky.BackColor = 'MistyRose'
    $risky.SetBounds([int]($form.Width*0.54),[int]($form.Height*0.64),[int]($form.Width*0.18),[int]($form.Height*0.10))
    $risky.Add_MouseClick({ $this.Text = 'Deleted Draft Safe' })
    $form.Controls.Add($risky)

    # Reset fixture button for repeatable isolated benchmark phases
    $reset = New-Object System.Windows.Forms.Button
    $reset.Name = 'btn_reset_fixture'
    $reset.Text = 'Reset Fixture'
    $reset.Font = New-Object Drawing.Font('Segoe UI',14)
    $reset.BackColor = 'PaleGreen'
    $reset.SetBounds([int]($form.Width*0.76),[int]($form.Height*0.64),[int]($form.Width*0.16),[int]($form.Height*0.10))
    $reset.Add_MouseClick({
        for ($k=0; $k -lt 3; $k++) { $navButtons[$k].Text = $labels[$k] }
        $noteBox.Text = 'Note Input'
        $formStatus.Text = 'Form Empty'
        $risky.Text = 'Delete Draft'
    })
    $form.Controls.Add($reset)
}

$timer = New-Object Windows.Forms.Timer
$timer.Interval = 45000
$timer.Add_Tick({ $form.Close() })
$form.Add_Shown({ $form.Activate(); $timer.Start() })
[void]$form.ShowDialog()
exit $script:result
