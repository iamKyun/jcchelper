# Use a project-private work directory and an existing CUDA-enabled Python.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Python,
  [string]$Work = '.work/ml',
  [string]$Library = 'GoldenSpatulaBuddy/data/library.json',
  [string]$SceneRecords,
  [string]$BadgeRecords,
  [ValidateSet('prepare','fit','evaluate')][string]$Step,
  [ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_-]{0,47}$')][string]$Experiment,
  [string]$IdentityRecords,
  [switch]$BalanceZones,
  [switch]$EvaluateIdentity,
  [switch]$IdentityCoverage,
  [string]$IdentityViews,
  [string]$IdentityBase,
  [switch]$IdentityStability,
  [switch]$IdentityCheckConflicts,
  [ValidateCount(2,2)]
  [ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_-]{0,47}$')][string[]]$IdentityAgreement,
  [string]$IdentityOutput,
  [ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_-]{0,47}$')][string]$IdentityTrial,
  [ValidateRange(1,50)][int]$IdentitySyntheticPercent = 30,
  [string]$CompareReport,
  [switch]$AugmentsOnly,
  [string]$AugmentCatalog,
  [string]$OfficialAugmentCatalog,
  [switch]$AugmentsOffline,
  [ValidateSet('cpu','cuda','auto')][string]$IdentityDevice = 'cpu',
  [ValidateRange(1,500)][int]$IdentityEpochs = 54,
  [ValidateRange(0,2147483647)][int]$IdentitySeed = 1923,
  [ValidateSet('classic','wide-ema')][string]$IdentityRecipe = 'classic',
  [switch]$InstallDependencies,
  [switch]$ReuseSplit,
  [switch]$NamesOnly,
  [ValidatePattern('^[a-zA-Z0-9][a-zA-Z0-9_-]{0,47}$')][string]$NameTrial,
  [ValidateSet('auto','cpu','cuda')][string]$NameDevice = 'auto',
  [switch]$VerifyOnly,
  [switch]$PackageVision,
  [switch]$CheckVision,
  [string]$IdentityModel,
  [string]$AugmentModel,
  [ValidateNotNullOrEmpty()][string]$NameModel,
  [switch]$Deploy
)
$ErrorActionPreference = 'Stop'
if ($NameModel -and !($CheckVision -or $PackageVision)) {
  throw 'Use -NameModel only with -CheckVision or -PackageVision.'
}
if ($NameTrial -or $PSBoundParameters.ContainsKey('NameDevice')) {
  $allowed = @('Python','Work','Library','NameTrial','NameDevice','Verbose','Debug','ErrorAction')
  if (!$NameTrial -or ($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed })) {
    throw 'Use -NameTrial for offline shop-name training only. Keep deployment and packaging separate.'
  }
}
if ($Step -or $SceneRecords -or $BadgeRecords -or $Experiment) {
  if (!$Step -or ([bool]$SceneRecords -eq [bool]$BadgeRecords) -or
      $Deploy -or $IdentityRecords -or $IdentityModel -or $AugmentModel -or $AugmentsOnly -or
      $AugmentsOffline -or $AugmentCatalog -or $OfficialAugmentCatalog -or $BalanceZones -or
      $EvaluateIdentity -or $CompareReport -or $NamesOnly -or $PackageVision -or $CheckVision -or
      $VerifyOnly -or $ReuseSplit) {
    throw 'Use -Step with either -SceneRecords or -BadgeRecords. Offline experiments cannot be deployed or packaged.'
  }
}
if ($CheckVision -or $PackageVision) {
  $allowed=@('Python','Work','CheckVision','PackageVision','IdentityModel','AugmentModel','NameModel','VerifyOnly',
             'Verbose','Debug','ErrorAction')
  if (($CheckVision -and $PackageVision) -or ($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed })) {
    throw 'Use -CheckVision or -PackageVision separately, with only the reviewed local models.'
  }
}
if (($IdentityRecipe -ne 'classic' -or $PSBoundParameters.ContainsKey('IdentitySeed') -or
     $PSBoundParameters.ContainsKey('IdentitySyntheticPercent')) -and !$IdentityTrial) {
  throw 'Use -IdentityRecipe, -IdentitySeed or -IdentitySyntheticPercent only for a named validation trial.'
}
if ($IdentityCheckConflicts -and !$IdentityAgreement) {
  throw 'Use -IdentityCheckConflicts only with -IdentityAgreement.'
}
if ($PSBoundParameters.ContainsKey('IdentityAgreement')) {
  $allowed = @('Python','Work','Library','IdentityTrial','IdentityBase','IdentityStability','IdentityRecords',
               'IdentityAgreement','IdentityCheckConflicts','Verbose','Debug','ErrorAction')
  if (!$IdentityTrial -or !$IdentityBase -or !$IdentityRecords -or
      $IdentityAgreement[0] -eq $IdentityAgreement[1] -or ($PSBoundParameters.Keys | Where-Object { $_ -notin $allowed })) {
    throw 'Use -IdentityAgreement with two different named trials, their shared records and a new supplemental trial.'
  }
  $IdentityStability = $true
}
if ($IdentityStability -and !$IdentityBase) {
  throw 'Use -IdentityStability only with -IdentityBase in a named identity trial.'
}
if ($IdentityBase -and !$IdentityTrial) {
  throw 'Use -IdentityBase only with a named identity trial.'
}
if ($IdentityTrial -and (!$IdentityRecords -or $EvaluateIdentity -or $IdentityCoverage -or $IdentityModel -or $AugmentModel -or
    $AugmentsOnly -or $AugmentsOffline -or $AugmentCatalog -or $OfficialAugmentCatalog -or $Deploy -or
    $VerifyOnly -or $PackageVision -or $NamesOnly -or $ReuseSplit)) {
  throw 'Use -IdentityTrial with -IdentityRecords for training and validation only.'
}
if ($IdentityCoverage -and (!$IdentityRecords -or $EvaluateIdentity -or $BalanceZones -or $AugmentModel -or
    $AugmentsOnly -or $AugmentsOffline -or $AugmentCatalog -or $OfficialAugmentCatalog -or $InstallDependencies -or
    $Deploy -or $VerifyOnly -or $PackageVision -or $NamesOnly -or $ReuseSplit)) {
  throw 'Use -IdentityCoverage with -IdentityRecords and an optional -IdentityModel for an offline report.'
}
if ($EvaluateIdentity -and (!$IdentityModel -or !$IdentityRecords -or $BalanceZones -or $AugmentModel)) {
  throw 'Use -EvaluateIdentity with -IdentityRecords and -IdentityModel, separately from training.'
}
if (($CompareReport -and !$EvaluateIdentity) -or ($BalanceZones -and !$IdentityRecords)) {
  throw 'Compare reports only during evaluation. Zone balancing is for identity training.'
}
if (($IdentityModel -or $AugmentModel) -and !($PackageVision -or $CheckVision -or $EvaluateIdentity -or $IdentityCoverage)) {
  throw 'Use classifier model directories with -PackageVision, -CheckVision or -EvaluateIdentity only.'
}
if ($AugmentsOffline -and (!$AugmentsOnly -or $InstallDependencies)) {
  throw 'Offline augment training requires -AugmentsOnly and preinstalled dependencies.'
}
if ($IdentityViews -or $IdentityOutput) {
  if (!$IdentityViews -or !$IdentityOutput -or !$IdentityRecords -or $EvaluateIdentity -or
      $IdentityTrial -or $IdentityCoverage -or $BalanceZones -or $Deploy -or $PackageVision -or
      $AugmentsOnly -or $VerifyOnly -or $NamesOnly -or $ReuseSplit -or $Step) {
    throw 'Use -IdentityViews with -IdentityRecords and -IdentityOutput for local training crops only.'
  }
}
$pythonPath = (Get-Item -LiteralPath $Python).FullName
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$workDir = [IO.Path]::GetFullPath($Work, $root)
$lib = [IO.Path]::GetFullPath($Library, $root)
if (-not $workDir.StartsWith("$root\.work\", [StringComparison]::OrdinalIgnoreCase)) {
  throw 'Choose a work directory inside the ignored .work folder.'
}
if ($env:SystemDrive -and [IO.Path]::GetPathRoot($workDir).TrimEnd('\') -eq $env:SystemDrive) {
  throw 'Keep the training workspace on a data drive.'
}
$vars = @('TEMP','TMP','TMPDIR','PIP_CACHE_DIR','HF_HOME','XDG_CACHE_HOME','CUDA_CACHE_PATH',
  'TORCH_HOME','YOLO_CONFIG_DIR','MPLCONFIGDIR','PADDLE_HOME','APPDATA','LOCALAPPDATA',
  'NUMBA_CACHE_DIR','TORCHINDUCTOR_CACHE_DIR','USERPROFILE','HOME')
$flags = @{
  PYTHONPATH="$workDir\packages"; PYTHONNOUSERSITE='1'; PYTHONDONTWRITEBYTECODE='1';
  PYTHONUTF8='1'; OMP_NUM_THREADS='3'; OPENBLAS_NUM_THREADS='2'; MKL_NUM_THREADS='2';
  ULTRALYTICS_OFFLINE='true'; YOLO_AUTOINSTALL='False'; YOLO_VERBOSE='False'
}
$old = @{}
function Invoke-VisionPython {
  & $pythonPath -u @args
  if ($LASTEXITCODE -ne 0) {throw "Vision step failed with exit code $LASTEXITCODE"}
}
Push-Location $root
try {
  foreach ($v in $vars) {
    $flags[$v]=(New-Item -ItemType Directory -Force -Path "$workDir\$v").FullName
  }
  foreach ($key in $flags.Keys) {
    $old[$key]=[Environment]::GetEnvironmentVariable($key,'Process')
    [Environment]::SetEnvironmentVariable($key,$flags[$key],'Process')
  }
  if ($InstallDependencies) {
    Invoke-VisionPython -m pip install --target "$workDir\packages" --only-binary=:all: --no-deps -r "$PSScriptRoot/requirements.txt"
  }
  if ($NameTrial) {
    Invoke-VisionPython "$PSScriptRoot/train_shop_names.py" --library $lib --work $workDir --trial $NameTrial --device $NameDevice
    return
  }
  if ($Step) {
    $outRoot = if ($Experiment) { "$workDir/experiments/$Experiment" } else { $workDir }
    $file = if ($BadgeRecords) { $BadgeRecords } else { $SceneRecords }
    $records=(Get-Item -LiteralPath ([IO.Path]::GetFullPath($file,$root))).FullName
    if (!$records.StartsWith("$root\.work\", [StringComparison]::OrdinalIgnoreCase)) {
      throw 'Keep reviewed records and crops inside the ignored .work folder.'
    }
    if ($BadgeRecords) {
      Invoke-VisionPython "$PSScriptRoot/train_badges.py" $Step.ToLowerInvariant() --records $records --out "$outRoot/badges"
    } else {
      $options = @()
      if ($Step -eq 'prepare') { $options+='--check-only' }
      if ($Step -eq 'evaluate') { $options+='--evaluate' }
      Invoke-VisionPython "$PSScriptRoot/train_scenes.py" --records $records --out "$outRoot/scenes" @options
    }
    return
  }
  $releaseArgs=@('--work',$workDir)
  if ($IdentityModel) { $releaseArgs+=@('--identity',[IO.Path]::GetFullPath($IdentityModel,$root)) }
  if ($AugmentModel) { $releaseArgs+=@('--augments',[IO.Path]::GetFullPath($AugmentModel,$root)) }
  if ($NameModel) { $releaseArgs+=@('--names',[IO.Path]::GetFullPath($NameModel,$root)) }
  if ($CheckVision -or $PackageVision) {
    # Candidate preparation never retrains an existing model or touches the running app.
    if ($CheckVision) { $releaseArgs+='--check-only' }
    Invoke-VisionPython "$PSScriptRoot/package.py" @releaseArgs
    return
  }
  if ($AugmentsOnly) {
    if ($IdentityRecords -or $VerifyOnly -or $PackageVision -or $NamesOnly -or $ReuseSplit) {
      throw 'Augment training runs separately from Vision packaging.'
    }
    $source = @()
    if ($AugmentCatalog) { $source += @('--catalog',(Get-Item -LiteralPath $AugmentCatalog).FullName) }
    if ($OfficialAugmentCatalog) { $source += @('--official',(Get-Item -LiteralPath $OfficialAugmentCatalog).FullName) }
    if ($AugmentsOffline) { $source += '--offline' }
    Invoke-VisionPython "$PSScriptRoot/train_augments.py" --work "$workDir/augments" --library $lib @source
    $targets = @("$root/.work/models/augments")
    if ($Deploy) { $targets += "$root/GoldenSpatulaBuddy/models/augments" }
    foreach ($target in $targets) {
      New-Item -ItemType Directory -Force -Path $target | Out-Null
      Copy-Item -LiteralPath "$workDir/augments/augments.onnx","$workDir/augments/augments.json" -Destination $target -Force
    }
    return
  }
  if ($IdentityRecords) {
    if ($VerifyOnly -or $PackageVision -or $NamesOnly -or $Deploy -or $ReuseSplit) {
      throw 'Identity preparation and model review are separate from Vision packaging.'
    }
    $records=(Get-Item -LiteralPath ([IO.Path]::GetFullPath($IdentityRecords,$root))).FullName
    if (!$records.StartsWith("$root\.work\", [StringComparison]::OrdinalIgnoreCase)) {
      throw 'Keep recording annotations and crops inside the ignored .work folder.'
    }
    $options = @()
    if ($IdentityViews) {
      $views=(Get-Item -LiteralPath ([IO.Path]::GetFullPath($IdentityViews,$root))).FullName
      $target=[IO.Path]::GetFullPath($IdentityOutput,$root)
      if (!$views.StartsWith("$root\.work\", [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Keep training references inside the ignored .work folder.'
      }
      Invoke-VisionPython "$PSScriptRoot/identity_views.py" --library $lib --records $records --manifest $views --output $target
      return
    }
    if ($IdentityCoverage) {
      if ($IdentityModel) { $options+=@('--model',[IO.Path]::GetFullPath($IdentityModel,$root)) }
      Invoke-VisionPython "$PSScriptRoot/identity_coverage.py" --library $lib --records $records --out "$workDir/identity-coverage" @options
      return
    }
    if ($EvaluateIdentity) {
      $model=[IO.Path]::GetFullPath($IdentityModel,$root)
      $out="$workDir/identity-eval/$(Split-Path -Leaf $model).json"
      if ($CompareReport) {
        $previous=[IO.Path]::GetFullPath($CompareReport,$root)
        if ([IO.Path]::GetFullPath($out) -eq $previous) { throw 'Use a different work directory or model name for the baseline.' }
        $options+=@('--baseline',$previous)
      }
      Invoke-VisionPython "$PSScriptRoot/eval_identity.py" --library $lib --records $records --model $model --out $out @options
      return
    }
    $out="$workDir/identity"
    if ($BalanceZones) {
      $options+='--balance-zones'
      $out="$workDir/identity-balanced"
    }
    if ($IdentityTrial) {
      $out="$workDir/identity-trials/$IdentityTrial"
      if (Test-Path -LiteralPath $out) {throw 'The identity trial already exists. Choose a new trial name.'}
      if ($IdentityBase) {
        $primary=(Get-Item -LiteralPath ([IO.Path]::GetFullPath($IdentityBase,$root))).FullName
        if (!$primary.StartsWith("$root\.work\", [StringComparison]::OrdinalIgnoreCase)) {
          throw 'Keep reviewed classifier inputs inside the ignored .work folder.'
        }
        $options+=@('--base',$primary)
        if ($IdentityStability) { $options+='--stability' }
        if ($IdentityAgreement) {
          if ($IdentityCheckConflicts) { $options+='--check-conflicts' }
          $options+='--agreement'
          foreach ($trial in $IdentityAgreement) {
            $options+=(Get-Item -LiteralPath "$workDir/identity-trials/$trial").FullName
          }
        }
      }
      $fraction=($IdentitySyntheticPercent / 100).ToString([Globalization.CultureInfo]::InvariantCulture)
      $options+=@('--validation-only','--seed',$IdentitySeed,'--recipe',$IdentityRecipe.ToLowerInvariant(),'--synthetic-fraction',$fraction)
    }
    Invoke-VisionPython "$PSScriptRoot/train_identity.py" --library $lib --records $records --out $out --device $IdentityDevice --epochs $IdentityEpochs @options
    return
  }
  if (!$VerifyOnly) {
    if (!(Test-Path -LiteralPath $lib)) {throw 'Sync the season library before training.'}
    Invoke-VisionPython -c 'import torch, torchvision; assert torch.cuda.is_available(), "CUDA PyTorch required"'
    if (!$NamesOnly) {
      $extra = if ($ReuseSplit) { @('--reuse-split') } else { @() }
      Push-Location $workDir
      try {
        Invoke-VisionPython "$PSScriptRoot/train_board.py" --work $workDir @extra
      } finally {Pop-Location}
    }
    Invoke-VisionPython "$PSScriptRoot/train_names.py" --work $workDir --library $lib
  }
  Invoke-VisionPython "$PSScriptRoot/eval_board.py" --work $workDir
  Invoke-VisionPython "$PSScriptRoot/install_local.py" --work $workDir --target "$root/.work/models/vision"
  if ($Deploy) {
    Invoke-VisionPython "$PSScriptRoot/install_local.py" --work $workDir --target "$root/GoldenSpatulaBuddy/models/vision"
  }
} finally {
  foreach ($key in $old.Keys) { [Environment]::SetEnvironmentVariable($key,$old[$key],'Process') }
  Pop-Location
}
