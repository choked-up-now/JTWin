# 强制设置控制台编码为 UTF-8
[System.Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8

# ==================== 模式选择 ====================
$Mode = 0
if ($args.Count -gt 0 -and $args[0] -match '^[1-5]$') {
    $Mode = [int]$args[0]
}

if ($Mode -eq 0) {
    Write-Host "`n=========================================" -ForegroundColor Cyan
    Write-Host " JiTuan Release Modes / 汲湍 发布模式选择" -ForegroundColor Cyan
    Write-Host "=========================================" -ForegroundColor Cyan
    Write-Host "  [1] 完整发版 / Full Release (Build + Package + Push + Release)"
    Write-Host "  [2] 编译 + 打包 / Build + Package (No Release, For Smoke Test)"
    Write-Host "  [3] 只编译 / Build Only"
    Write-Host "  [4] 重新打包 + 发版 / Repackage + Release"
    Write-Host "  [5] 只发版 / Release Only (Skip Build & Package)"
    while ($true) {
        $choice = Read-Host "`n输入序号 / Enter mode (1-5, default 2)"
        if ([string]::IsNullOrWhiteSpace($choice)) { $Mode = 2; break }
        if ($choice -match '^[1-5]$') { $Mode = [int]$choice; break }
        Write-Host "无效输入 / Invalid input, please enter 1-5" -ForegroundColor Red
    }
}

$doBuild   = $Mode -in @(1, 2, 3)
$doPackage = $Mode -in @(1, 2, 4)
$doRelease = $Mode -in @(1, 4, 5)

$modeName = @{
    1 = "完整发版 / Full Release"
    2 = "编译 + 打包 / Build + Package"
    3 = "只编译 / Build Only"
    4 = "重新打包 + 发版 / Repackage + Release"
    5 = "只发版 / Release Only"
}[$Mode]

if (-not $modeName) { $modeName = "未知模式 / Unknown Mode" }

Write-Host "`n[模式/Mode $Mode] $modeName | 编译/Build=$doBuild 打包/Package=$doPackage 发版/Release=$doRelease" -ForegroundColor Cyan

try {
    Write-Host "=========================================" -ForegroundColor Cyan
    Write-Host " 汲湍 (JiTuan) Build & Release Pipeline" -ForegroundColor Cyan
    Write-Host "=========================================" -ForegroundColor Cyan

    # 1. 提取版本号（所有模式都要）
    $cargoToml = Get-Content "Cargo.toml" -Raw
    $versionMatch = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"(.*?)"')
    if (-not $versionMatch.Success) { throw "无法从 Cargo.toml 读取版本号 / Cannot read version from Cargo.toml" }
    $version = $versionMatch.Groups[1].Value
    $tag = "v${version}"
    Write-Host "[信息/Info] 当前版本 / Current version: $tag"

    $releaseDir = "installer\JiTuan_Release"
    $exePath = "installer\Output\JiTuan_v${version}_Setup.exe"

    # 如果是重新编译，先清理目录里的旧 exe，防止历史垃圾文件被打包
    if ($doBuild -and (Test-Path $releaseDir)) {
        Write-Host "[信息/Info] 清理历史产物 / Cleaning old artifacts in $releaseDir..."
        Get-ChildItem "$releaseDir\*.exe" -ErrorAction SilentlyContinue | Remove-Item -Force
    }

    # ==================== 2. 同步 .nsi 版本号（仅打包时） ====================
    if ($doPackage) {
        Write-Host "[信息/Info] 同步版本号到 NSIS 脚本 / Syncing version to NSIS script..."
        $nsiPath = "installer\JiTuan.nsi"
        if (-not (Test-Path $nsiPath)) { throw "找不到 $nsiPath 文件 / File not found: $nsiPath" }

        $nsiContent = [System.IO.File]::ReadAllText((Resolve-Path $nsiPath), [System.Text.Encoding]::UTF8)
        
        # 清理开头可能存在的 BOM 和隐藏字符
        $nsiContent = $nsiContent -replace '^[\uFEFF\u200B\s]+', ''
        
        # 正则替换版本号
        $nsiContent = $nsiContent -replace '!define APP_VERSION ".*"', "!define APP_VERSION `"$version`""
        
        # 写入时带 BOM，NSIS 处理中文必须带 BOM
        [System.IO.File]::WriteAllText((Resolve-Path $nsiPath), $nsiContent, (New-Object System.Text.UTF8Encoding($true)))

        if (-not (Test-Path $releaseDir)) { New-Item -ItemType Directory -Path $releaseDir | Out-Null }
    }

    # ==================== 3. 编译（仅 $doBuild） ====================
    if ($doBuild) {
        Write-Host "`n[1/5] 正在编译 Release 版本 / Compiling Release build..." -ForegroundColor Yellow

        Write-Host "-> 编译 Headless 主程序 / Compiling Headless Core..." -ForegroundColor Cyan
        cargo build --release --bin jituan
        if ($LASTEXITCODE -ne 0) { throw "编译主程序失败 / Core compilation failed!" }
        Copy-Item "D:\Rust\target\release\jituan.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 GUI 插件 / Compiling GUI Plugin..." -ForegroundColor Cyan
        cargo build --release --features gui --bin jituan-gui
        if ($LASTEXITCODE -ne 0) { throw "编译 GUI 插件失败 / GUI compilation failed!" }
        Copy-Item "D:\Rust\target\release\jituan-gui.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 CLI 前端 / Compiling CLI Tool..." -ForegroundColor Cyan
        cargo build --release --features cli,p2p --bin jituan-cli
        if ($LASTEXITCODE -ne 0) { throw "编译 CLI 失败 / CLI compilation failed!" }
        Copy-Item "D:\Rust\target\release\jituan-cli.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 P2P 引擎插件 / Compiling P2P Plugin..." -ForegroundColor Cyan
        cargo build --release --features p2p --bin jituan-p2p
        if ($LASTEXITCODE -ne 0) { throw "编译 P2P 插件失败 / P2P compilation failed!" }
        Copy-Item "D:\Rust\target\release\jituan-p2p.exe" -Destination "$releaseDir\" -Force

        # 体积汇总，方便判断 feature 隔离是否生效
        Write-Host "`n[产物体积 / Artifact Sizes]" -ForegroundColor Cyan
        Get-ChildItem "$releaseDir\jituan*.exe" |
            Sort-Object Name |
            ForEach-Object { Write-Host ("  {0,-22} {1,8:N2} MB" -f $_.Name, ($_.Length / 1MB)) }
    } else {
        Write-Host "`n[1/5] 跳过编译 / Skipping build (Reusing artifacts in $releaseDir)" -ForegroundColor Yellow
        $required = @("jituan.exe", "jituan-gui.exe", "jituan-cli.exe", "jituan-p2p.exe")
        foreach ($exe in $required) {
            if (-not (Test-Path "$releaseDir\$exe")) { throw "缺少产物 $releaseDir\$exe，无法重新打包 / Missing artifact $releaseDir\$exe. Please use Mode 1 or 2." }
        }
    }

    # ==================== 4. 准备打包文件（仅 $doPackage） ====================
    if ($doPackage) {
        Write-Host "`n[2/5] 正在准备打包文件 / Preparing files for packaging..." -ForegroundColor Yellow
        if (Test-Path "LICENSE") { Copy-Item "LICENSE" -Destination $releaseDir -Force }
        if (Test-Path "NOTICE")  { Copy-Item "NOTICE"  -Destination $releaseDir -Force }
    } else {
        Write-Host "`n[2/5] 跳过准备打包文件 / Skipping prepare packaging files (Mode $Mode)" -ForegroundColor Yellow
    }

    # ==================== 5. NSIS 打包（仅 $doPackage） ====================
    if ($doPackage) {
        Write-Host "`n[3/5] 正在调用 NSIS 生成安装包 / Invoking NSIS to build installer..." -ForegroundColor Yellow
        # 指向你 D 盘的 NSIS 路径
        $makensisPath = "D:\NSIS\makensis.exe"
        if (-not (Test-Path $makensisPath)) { throw "找不到 NSIS / NSIS not found: $makensisPath" }
        
        & $makensisPath "installer\JiTuan.nsi"
        if ($LASTEXITCODE -ne 0) { throw "NSIS 编译失败 / NSIS compilation failed." }

        if (-not (Test-Path $exePath)) { throw "找不到生成的安装包 / Installer not found: $exePath" }
        Write-Host "[成功/Success] 安装包已生成 / Installer generated: $exePath" -ForegroundColor Green
    } else {
        Write-Host "`n[3/5] 跳过打包 / Skipping packaging (Mode $Mode)" -ForegroundColor Yellow
    }

    # ==================== 6. 发版前置检查 + Git 推送（仅 $doRelease） ====================
    if ($doRelease) {
        if (-not (Test-Path $exePath)) { throw "找不到安装包 $exePath，无法发版 / Installer not found, cannot release. Please run Mode 2 first." }

        $secretPath = "..\secret.txt"
        if (-not (Test-Path $secretPath)) { throw "未找到 $secretPath / $secretPath not found. Put Token in parent directory." }
        $token = (Get-Content $secretPath -Raw).Trim()
        if ([string]::IsNullOrEmpty($token)) { throw "读取 Token 失败 / Failed to read Token." }

        Write-Host "`n[4/5] 正在推送到 AtomGit / Pushing to AtomGit..." -ForegroundColor Yellow
        git add .
        git diff-index --quiet HEAD
        if ($LASTEXITCODE -ne 0) { git commit -m "chore: release $tag" } else { Write-Host "[Git] 无文件变更 / No changes, skip commit." }
        git tag -f $tag

        $pushUrl = "https://oauth2:${token}@atomgit.com/choked-up-now/JTWin.git"
        git push $pushUrl main -f
        git push $pushUrl $tag -f
        if ($LASTEXITCODE -ne 0) {
            Write-Host "[警告/Warning] Git 推送失败 / Git push failed." -ForegroundColor Yellow
        } else {
            Write-Host "[成功/Success] 代码和 Tag 已推送 / Code and Tag pushed." -ForegroundColor Green
        }
    } else {
        Write-Host "`n[4/5] 跳过 Git 推送 / Skipping Git push (Mode $Mode)" -ForegroundColor Yellow
    }

    # ==================== 7. 创建 Release + 上传附件（仅 $doRelease） ====================
    if ($doRelease) {
        Write-Host "`n[5/5] 正在创建 AtomGit Release 并上传 / Creating Release and uploading..." -ForegroundColor Yellow

        $headers = @{ "PRIVATE-TOKEN" = $token }
        $apiBase = "https://api.atomgit.com/api/v5"
        $repoOwner = "choked-up-now"
        $repoName = "JTWin"
        $releaseApiUrl = "${apiBase}/repos/${repoOwner}/${repoName}/releases"

        Write-Host "[信息/Info] 正在创建 Release / Creating Release..."
        
        $notesPath = "release_notes.md"
        $releaseBody = "Auto build by pipeline."
        if (Test-Path $notesPath) {
            $releaseBody = [System.IO.File]::ReadAllText((Resolve-Path $notesPath), [System.Text.Encoding]::UTF8).Trim()
        }

        $dateStr = Get-Date -Format "yyyyMMdd"
        $releaseTitle = "JiTuan $tag $dateStr"
        $latestCommit = (git rev-parse HEAD).Trim()

        $isPrerelease = $version -match "-"

        $bodyObject = @{
            tag_name         = $tag
            name             = $releaseTitle
            body             = $releaseBody
            target_commitish = $latestCommit
        }

        if ($isPrerelease) {
            Write-Host "[信息/Info] 检测到预发布版本 / Pre-release detected." -ForegroundColor Yellow
            $bodyObject["prerelease"] = $true
            $bodyObject["release_status"] = "pre"
        } else {
            Write-Host "[信息/Info] 正式版本 / Official release." -ForegroundColor Green
            $bodyObject["prerelease"] = $false
            $bodyObject["release_status"] = "latest"
        }

        $jsonBody = $bodyObject | ConvertTo-Json -Depth 10
        $utf8Bytes = [System.Text.Encoding]::UTF8.GetBytes($jsonBody)

        try {
            $response = Invoke-RestMethod -Uri $releaseApiUrl -Method Post -Headers $headers -ContentType "application/json; charset=utf-8" -Body $utf8Bytes -ErrorAction Stop
            Write-Host "[成功/Success] Release 创建成功 / Release created!" -ForegroundColor Green
        } catch {
            $statusCode = if ($_.Exception.Response) { [int]$_.Exception.Response.StatusCode } else { 0 }
            if ($statusCode -eq 409) {
                Write-Host "[警告/Warning] Release 已存在，尝试更新 / Release exists, trying to update..." -ForegroundColor Yellow
                $updateApiUrl = "${apiBase}/repos/${repoOwner}/${repoName}/releases/${tag}"
                try {
                    $patchResponse = Invoke-RestMethod -Uri $updateApiUrl -Method Patch -Headers $headers -ContentType "application/json; charset=utf-8" -Body $utf8Bytes -ErrorAction Stop
                    Write-Host "[成功/Success] 已有 Release 已更新 / Existing Release updated!" -ForegroundColor Green
                } catch {
                    Write-Host "[警告/Warning] 无法更新已有 Release / Failed to update existing Release. Continuing upload." -ForegroundColor Yellow
                }
            } else {
                throw "创建 Release 失败 / Failed to create Release: $($_.Exception.Message)"
            }
        }

        # 8. 上传附件
        $fileName = Split-Path $exePath -Leaf
        Write-Host "[信息/Info] 正在获取附件上传地址 / Getting upload URL..."
        $uploadUrlApi = "${apiBase}/repos/${repoOwner}/${repoName}/releases/${tag}/upload_url?file_name=${fileName}"
        
        try {
            $uploadMeta = Invoke-RestMethod -Uri $uploadUrlApi -Method Get -Headers $headers -ErrorAction Stop
            $signedUrl = $uploadMeta.url
            $uploadHeaders = @{}
            $uploadMeta.headers.PSObject.Properties | ForEach-Object { $uploadHeaders[$_.Name] = $_.Value }

            Write-Host "[信息/Info] 正在上传安装包 / Uploading installer (PUT)..."
            
            $client = [System.Net.Http.HttpClient]::new()
            
            foreach ($key in $uploadHeaders.Keys) {
                if ($key -eq "Content-Type") { continue }
                $client.DefaultRequestHeaders.Add($key, $uploadHeaders[$key])
            }

            $fileStream = [System.IO.File]::OpenRead((Resolve-Path $exePath))
            $streamContent = [System.Net.Http.StreamContent]::new($fileStream)
            $contentType = if ($uploadHeaders["Content-Type"]) { $uploadHeaders["Content-Type"] } else { "application/octet-stream" }
            $streamContent.Headers.ContentType = [System.Net.Http.Headers.MediaTypeHeaderValue]::Parse($contentType)

            $result = $client.PutAsync($signedUrl, $streamContent).Result
            $resultJson = $result.Content.ReadAsStringAsync().Result

            if ($result.IsSuccessStatusCode) {
                Write-Host "[成功/Success] 附件上传成功 / Attachment uploaded!" -ForegroundColor Green
                Write-Host "=========================================" -ForegroundColor Cyan
                Write-Host "🎉 Release pipeline completed / 发版流程圆满结束！" -ForegroundColor Cyan
                Write-Host "=========================================" -ForegroundColor Cyan
            } else {
                throw "附件上传失败 / Upload failed ($($result.StatusCode)): $resultJson"
            }
        } catch {
            Write-Host "[错误/Error] 上传异常 / Upload error: $($_.Exception.Message)" -ForegroundColor Red
        } finally {
            if ($fileStream) { $fileStream.Dispose() }
            if ($client) { $client.Dispose() }
        }
    } else {
        Write-Host "`n[5/5] 跳过 Release 上传 / Skipping Release upload (Mode $Mode)" -ForegroundColor Yellow
        Write-Host "=========================================" -ForegroundColor Cyan
        Write-Host "构建完成（未发版）/ Build complete (No release)." -ForegroundColor Cyan
        Write-Host "产物位于 / Artifacts: $releaseDir & $exePath" -ForegroundColor Cyan
        Write-Host "=========================================" -ForegroundColor Cyan
    }

} catch {
    Write-Host "`n❌ [致命错误 / Fatal] $($_.Exception.Message)" -ForegroundColor Red
}

Read-Host "`n按回车键退出 / Press Enter to exit..."