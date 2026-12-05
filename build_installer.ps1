# Copyright (C) 2026 choked-up-now
# SPDX-License-Identifier: AGPL-3.0-only

# 强制设置控制台编码为 UTF-8
[System.Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8

# 强行将 llvm-mingw 注入 PATH 最前，确保 Clang 和 LLVM 工具被优先使用
$env:PATH = "D:\llvm-mingw\bin;" + $env:PATH

$Mode = 0
if ($args.Count -gt 0 -and $args[0] -match '^[1-5]$') {
    $Mode = [int]$args[0]
}

if ($Mode -eq 0) {
    Write-Host "`n=========================================" -ForegroundColor Cyan
    Write-Host " JiTuan Release Modes / 汲湍 发布模式选择" -ForegroundColor Cyan
    Write-Host "=========================================" -ForegroundColor Cyan
    Write-Host "  [1] 完整发版 / Full Release"
    Write-Host "  [2] 编译 + 打包 / Build + Package"
    Write-Host "  [3] 只编译 / Build Only"
    Write-Host "  [4] 重新打包 + 发版 / Repackage + Release"
    Write-Host "  [5] 只发版 / Release Only"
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

    $cargoToml = Get-Content "Cargo.toml" -Raw
    $versionMatch = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"(.*?)"')
    if (-not $versionMatch.Success) { throw "无法从 Cargo.toml 读取版本号" }
    $version = $versionMatch.Groups[1].Value
    $tag = "v${version}"
    Write-Host "[信息/Info] 当前版本 / Current version: $tag"

    $releaseDir = "installer\JiTuan_Release"
    $outputDir = "installer\Output"
    $exePath = "$outputDir\JiTuan_v${version}_Setup.exe"
    $linuxTarPath = "$outputDir\JiTuan-${tag}-Linux-x86_64.tar.gz"
    $linuxTarPathWsl = "/mnt/e/JiTuan/JiTuanWin/installer/Output/JiTuan-${tag}-Linux-x86_64.tar.gz"
    
    $targetDir = "D:\Rust\target\x86_64-pc-windows-gnullvm\release"

    if ($doBuild -and (Test-Path $releaseDir)) {
        Write-Host "[信息/Info] 清理历史产物 / Cleaning old artifacts..." -ForegroundColor Yellow
        Get-ChildItem "$releaseDir\*.exe" -ErrorAction SilentlyContinue | Remove-Item -Force
    }

    if ($doPackage) {
        Write-Host "[信息/Info] 同步版本号到 NSIS 脚本 / Syncing version..." -ForegroundColor Yellow
        $nsiPath = "installer\JiTuan.nsi"
        if (-not (Test-Path $nsiPath)) { throw "找不到 $nsiPath" }
        $nsiContent = [System.IO.File]::ReadAllText((Resolve-Path $nsiPath), [System.Text.Encoding]::UTF8)
        $nsiContent = $nsiContent -replace '^[\uFEFF\u200B\s]+', ''
        $nsiContent = $nsiContent -replace '!define APP_VERSION ".*"', "!define APP_VERSION `"$version`""
        [System.IO.File]::WriteAllText((Resolve-Path $nsiPath), $nsiContent, (New-Object System.Text.UTF8Encoding($true)))
        if (-not (Test-Path $releaseDir)) { New-Item -ItemType Directory -Path $releaseDir | Out-Null }
        if (-not (Test-Path $outputDir)) { New-Item -ItemType Directory -Path $outputDir | Out-Null }
    }

    if ($doBuild) {
        Write-Host "`n[1/5] 正在编译 Release 版本 / Compiling Release build..." -ForegroundColor Yellow

        Write-Host "-> 编译 Windows Headless 主程序..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --bin jituan
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows 主程序失败" }
        Copy-Item "$targetDir\jituan.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 Windows GUI 插件..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --features gui --bin jituan-gui
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows GUI 插件失败" }
        Copy-Item "$targetDir\jituan-gui.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 Windows CLI 前端..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --features cli --bin jituan-cli
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows CLI 失败" }
        Copy-Item "$targetDir\jituan-cli.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 Windows HTTP 引擎插件 (标准版)..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --features http --bin jituan-http
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows HTTP 插件失败" }
        Copy-Item "$targetDir\jituan-http.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 Windows HTTP Lite 引擎插件..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --features http-lite --bin jituan-http-lite
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows HTTP Lite 插件失败" }
        Copy-Item "$targetDir\jituan-http-lite.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 Windows P2P 引擎插件..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --features p2p --bin jituan-p2p
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows P2P 插件失败" }
        Copy-Item "$targetDir\jituan-p2p.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 Windows FTP 引擎插件..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --features ftp --bin jituan-ftp
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows FTP 插件失败" }
        Copy-Item "$targetDir\jituan-ftp.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 Windows Hash 校验插件..." -ForegroundColor Cyan
        cargo build --release --target x86_64-pc-windows-gnullvm --features hash --bin jituan-hash
        if ($LASTEXITCODE -ne 0) { throw "编译 Windows Hash 插件失败" }
        Copy-Item "$targetDir\jituan-hash.exe" -Destination "$releaseDir\" -Force

        Write-Host "`n-> 编译 Linux 全功能版本 (通过 WSL)..." -ForegroundColor Magenta
        wsl bash -c "source ~/.cargo/env && cd /mnt/e/JiTuan/JiTuanWin && cargo build --release --features full"
        if ($LASTEXITCODE -ne 0) { throw "编译 Linux 版本失败" }

        Write-Host "`n[Windows 产物体积 / Windows Artifact Sizes]" -ForegroundColor Cyan
        Get-ChildItem "$releaseDir\jituan*.exe" |
            Sort-Object Name |
            ForEach-Object { Write-Host ("  {0,-22} {1,8:N2} MB" -f $_.Name, ($_.Length / 1MB)) }
    } else {
        Write-Host "`n[1/5] 跳过编译 / Skipping build" -ForegroundColor Yellow
        $required = @("jituan.exe", "jituan-gui.exe", "jituan-cli.exe", "jituan-http.exe", "jituan-http-lite.exe", "jituan-p2p.exe", "jituan-ftp.exe", "jituan-hash.exe")
        foreach ($exe in $required) {
            if (-not (Test-Path "$releaseDir\$exe")) { throw "缺少产物: $releaseDir\$exe" }
        }
    }

    if ($doPackage) {
        Write-Host "`n[2/5] 正在准备打包文件 / Preparing files..." -ForegroundColor Yellow
        if (Test-Path "LICENSE") { Copy-Item "LICENSE" -Destination $releaseDir -Force }
        if (Test-Path "NOTICE")  { Copy-Item "NOTICE"  -Destination $releaseDir -Force }
        if (Test-Path "installer\Info.plist") { Copy-Item "installer\Info.plist" -Destination "$releaseDir\" -Force }
        if (Test-Path "build_mac.sh") { Copy-Item "build_mac.sh" -Destination "$releaseDir\" -Force }
    } else {
        Write-Host "`n[2/5] 跳过准备打包文件" -ForegroundColor Yellow
    }

    if ($doPackage) {
        Write-Host "`n[3/5] 正在生成安装包与压缩包..." -ForegroundColor Yellow
        
        $makensisPath = "D:\NSIS\makensis.exe"
        if (-not (Test-Path $makensisPath)) { throw "找不到 NSIS: $makensisPath" }
        & $makensisPath "installer\JiTuan.nsi"
        if ($LASTEXITCODE -ne 0) { throw "NSIS 编译失败" }
        Write-Host "[成功/Success] Windows 安装包已生成: $exePath" -ForegroundColor Green

        Write-Host "-> 正在打包 Linux 产物..." -ForegroundColor Cyan
        wsl bash -c "source ~/.cargo/env && cd /mnt/e/JiTuan/JiTuanWin/target/release && tar -czvf $linuxTarPathWsl jituan jituan-cli jituan-http jituan-http-lite jituan-p2p jituan-ftp jituan-hash jituan-gui ../../LICENSE ../../NOTICE"
        if ($LASTEXITCODE -ne 0) { throw "Linux 打包失败" }
        Write-Host "[成功/Success] Linux 压缩包已生成: $linuxTarPath" -ForegroundColor Green

    } else {
        Write-Host "`n[3/5] 跳过打包" -ForegroundColor Yellow
    }

    if ($doRelease) {
        if (-not (Test-Path $exePath)) { throw "找不到 Windows 安装包" }

        $secretPath = "..\secret.txt"
        if (-not (Test-Path $secretPath)) { throw "未找到 $secretPath" }
        $token = (Get-Content $secretPath -Raw).Split("`n")[0].Trim()
        if ([string]::IsNullOrEmpty($token)) { throw "读取 Token 失败" }

        Write-Host "`n[4/5] 正在推送到 AtomGit..." -ForegroundColor Yellow
        git add .
        git diff-index --quiet HEAD
        if ($LASTEXITCODE -ne 0) { git commit -m "chore: release $tag" } else { Write-Host "[Git] 无变更" }
        git tag -f $tag

        $pushUrl = "https://oauth2:${token}@atomgit.com/choked-up-now/JTWin.git"
        git push $pushUrl main -f
        git push $pushUrl $tag -f
        if ($LASTEXITCODE -ne 0) {
            Write-Host "[警告/Warning] Git 推送失败" -ForegroundColor Yellow
        } else {
            Write-Host "[成功/Success] 推送成功" -ForegroundColor Green
        }
    } else {
        Write-Host "`n[4/5] 跳过 Git 推送" -ForegroundColor Yellow
    }

    if ($doRelease) {
        Write-Host "`n[5/5] 正在创建 AtomGit Release 并上传 Win+Linux 产物..." -ForegroundColor Yellow

        $headers = @{ "PRIVATE-TOKEN" = $token }
        $apiBase = "https://api.atomgit.com/api/v5"
        $repoOwner = "choked-up-now"
        $repoName = "JTWin"
        $releaseApiUrl = "${apiBase}/repos/${repoOwner}/${repoName}/releases"

        $notesPath = "release_notes.md"
        $releaseBody = "Auto build by pipeline."
        if (Test-Path $notesPath) {
            $releaseBody = [System.IO.File]::ReadAllText((Resolve-Path $notesPath), [System.Text.Encoding]::UTF8).Trim()
        }

        $dateStr = Get-Date -Format "yyyyMMdd"
        $releaseTitle = "汲湍 $tag $dateStr"
        $latestCommit = (git rev-parse HEAD).Trim()
        $isPrerelease = $version -match "-"

        $bodyObject = @{
            tag_name         = $tag
            name             = $releaseTitle
            body             = $releaseBody
            target_commitish = $latestCommit
        }

        if ($isPrerelease) {
            $bodyObject["prerelease"] = $true
            $bodyObject["release_status"] = "pre"
        } else {
            $bodyObject["prerelease"] = $false
            $bodyObject["release_status"] = "latest"
        }

        $jsonBody = $bodyObject | ConvertTo-Json -Depth 10
        $utf8Bytes = [System.Text.Encoding]::UTF8.GetBytes($jsonBody)

        try {
            $response = Invoke-RestMethod -Uri $releaseApiUrl -Method Post -Headers $headers -ContentType "application/json; charset=utf-8" -Body $utf8Bytes -ErrorAction Stop
            Write-Host "[成功/Success] Release 创建成功" -ForegroundColor Green
        } catch {
            $statusCode = if ($_.Exception.Response) { [int]$_.Exception.Response.StatusCode } else { 0 }
            if ($statusCode -eq 409) {
                Write-Host "[警告/Warning] Release 已存在，尝试更新..." -ForegroundColor Yellow
                $updateApiUrl = "${apiBase}/repos/${repoOwner}/${repoName}/releases/${tag}"
                try {
                    $patchResponse = Invoke-RestMethod -Uri $updateApiUrl -Method Patch -Headers $headers -ContentType "application/json; charset=utf-8" -Body $utf8Bytes -ErrorAction Stop
                    Write-Host "[成功/Success] 已有 Release 已更新" -ForegroundColor Green
                } catch {
                    Write-Host "[警告/Warning] 无法更新 Release" -ForegroundColor Yellow
                }
            } else {
                throw "创建 Release 失败: $($_.Exception.Message)"
            }
        }

        $filesToUpload = @()
        if (Test-Path $exePath) { $filesToUpload += $exePath }
        if (Test-Path $linuxTarPath) { $filesToUpload += $linuxTarPath }

        foreach ($file in $filesToUpload) {
            $fileName = Split-Path $file -Leaf
            Write-Host "[信息/Info] 获取 $fileName 上传地址..." -ForegroundColor Yellow
            $uploadUrlApi = "${apiBase}/repos/${repoOwner}/${repoName}/releases/${tag}/upload_url?file_name=${fileName}"
            
            try {
                $uploadMeta = Invoke-RestMethod -Uri $uploadUrlApi -Method Get -Headers $headers -ErrorAction Stop
                $signedUrl = $uploadMeta.url
                $uploadHeaders = @{}
                $uploadMeta.headers.PSObject.Properties | ForEach-Object { $uploadHeaders[$_.Name] = $_.Value }

                Write-Host "[信息/Info] 上传 $fileName ..." -ForegroundColor Yellow
                
                $client = [System.Net.Http.HttpClient]::new()
                
                foreach ($key in $uploadHeaders.Keys) {
                    if ($key -eq "Content-Type") { continue }
                    $client.DefaultRequestHeaders.Add($key, $uploadHeaders[$key])
                }

                $fileStream = [System.IO.File]::OpenRead((Resolve-Path $file))
                $streamContent = [System.Net.Http.StreamContent]::new($fileStream)
                $contentType = if ($uploadHeaders["Content-Type"]) { $uploadHeaders["Content-Type"] } else { "application/octet-stream" }
                $streamContent.Headers.ContentType = [System.Net.Http.Headers.MediaTypeHeaderValue]::Parse($contentType)

                $result = $client.PutAsync($signedUrl, $streamContent).Result
                $resultJson = $result.Content.ReadAsStringAsync().Result

                if ($result.IsSuccessStatusCode) {
                    Write-Host "[成功/Success] $fileName 上传成功" -ForegroundColor Green
                } else {
                    Write-Host "[错误/Error] $fileName 上传失败 ($($result.StatusCode)): $resultJson" -ForegroundColor Red
                }
            } catch {
                Write-Host "[错误/Error] $fileName 上传异常: $($_.Exception.Message)" -ForegroundColor Red
            } finally {
                if ($fileStream) { $fileStream.Dispose() }
                if ($client) { $client.Dispose() }
            }
        }

        Write-Host "=========================================" -ForegroundColor Cyan
        Write-Host "🎉 发版流程圆满结束！" -ForegroundColor Cyan
        Write-Host "（macOS 版本稍后由 GitHub Actions 自动补全并推送到该 Release）" -ForegroundColor Magenta
        Write-Host "=========================================" -ForegroundColor Cyan
    } else {
        Write-Host "`n[5/5] 跳过 Release 上传" -ForegroundColor Yellow
        Write-Host "=========================================" -ForegroundColor Cyan
        Write-Host "构建完成。产物位于: $releaseDir, $exePath, $linuxTarPath" -ForegroundColor Cyan
        Write-Host "=========================================" -ForegroundColor Cyan
    }

} catch {
    Write-Host "`n❌ [致命错误] $($_.Exception.Message)" -ForegroundColor Red
}

Read-Host "`n按回车键退出 / Press Enter to exit..."