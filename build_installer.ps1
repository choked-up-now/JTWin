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
    Write-Host " 汲湍 (JiTuan) 发布模式选择" -ForegroundColor Cyan
    Write-Host "=========================================" -ForegroundColor Cyan
    Write-Host "  [1] 完整发版：编译 + 打包 + Git 推送 + Release 上传"
    Write-Host "  [2] 编译 + 打包，不发版（冒烟用，推荐日常）"
    Write-Host "  [3] 只编译，不打包（快速验证体积/产物）"
    Write-Host "  [4] 重新打包 + 发版（复用已有编译产物）"
    Write-Host "  [5] 只发版（复用已有安装包，跳过编译和打包）"
    while ($true) {
        $choice = Read-Host "`n输入序号 (1-5，默认 2)"
        if ([string]::IsNullOrWhiteSpace($choice)) { $Mode = 2; break }
        if ($choice -match '^[1-5]$') { $Mode = [int]$choice; break }
        Write-Host "无效输入，请输入 1-5" -ForegroundColor Red
    }
}

$doBuild   = $Mode -in @(1, 2, 3)
$doPackage = $Mode -in @(1, 2, 4)
$doRelease = $Mode -in @(1, 4, 5)

$modeName = @{
    1 = "完整发版"
    2 = "编译 + 打包，不发版"
    3 = "只编译"
    4 = "重新打包 + 发版"
    5 = "只发版"
}[$Mode]

if (-not $modeName) { $modeName = "未知模式" }

Write-Host "`n[模式 $Mode] $modeName  |  编译=$doBuild  打包=$doPackage  发版=$doRelease" -ForegroundColor Cyan

try {
    Write-Host "=========================================" -ForegroundColor Cyan
    Write-Host " 汲湍 (JiTuan) 自动构建与发布流水线" -ForegroundColor Cyan
    Write-Host "=========================================" -ForegroundColor Cyan

    # 1. 提取版本号（所有模式都要）
    $cargoToml = Get-Content "Cargo.toml" -Raw
    $versionMatch = [regex]::Match($cargoToml, '(?m)^version\s*=\s*"(.*?)"')
    if (-not $versionMatch.Success) { throw "无法从 Cargo.toml 读取版本号" }
    $version = $versionMatch.Groups[1].Value
    $tag = "v${version}"
    Write-Host "[信息] 当前版本: $tag"

    $releaseDir = "installer\JiTuan_Release"
    $exePath = "installer\Output\JiTuan_${tag}_Setup.exe"

    # 如果是重新编译，先清理目录里的旧 exe，防止历史垃圾文件被打包
    if ($doBuild -and (Test-Path $releaseDir)) {
        Write-Host "[信息] 清理 $releaseDir 中的历史产物..."
        Get-ChildItem "$releaseDir\*.exe" -ErrorAction SilentlyContinue | Remove-Item -Force
    }

    # ==================== 2. 同步 .iss 版本号（仅打包时） ====================
    if ($doPackage) {
        Write-Host "[信息] 正在同步版本号到安装脚本..."
        $issPath = "installer\JiTuan.iss"
        if (-not (Test-Path $issPath)) { throw "找不到 $issPath 文件！" }

        $issContent = [System.IO.File]::ReadAllText((Resolve-Path $issPath), [System.Text.Encoding]::UTF8)
        
        # 清理开头可能存在的 BOM(\uFEFF)、零宽空格(\u200B) 以及多余空行
        # 确保 #define 绝对在第一行开头，防止 Inno Setup 解析失败
        $issContent = $issContent -replace '^[\uFEFF\u200B\s]+', ''
        
        $issContent = $issContent -replace '#define MyAppVersion ".*"', "#define MyAppVersion `"$version`""
        
        # 写入时带 BOM（UTF-8 with BOM），Inno Setup 处理中文字符需要 BOM
        [System.IO.File]::WriteAllText((Resolve-Path $issPath), $issContent, (New-Object System.Text.UTF8Encoding($true)))

        if (-not (Test-Path $releaseDir)) { New-Item -ItemType Directory -Path $releaseDir | Out-Null }
    }

    # ==================== 3. 编译（仅 $doBuild） ====================
    if ($doBuild) {
        Write-Host "`n[1/5] 正在编译 Release 版本..." -ForegroundColor Yellow

        Write-Host "-> 编译 Headless 主程序 (零 GUI / 零 P2P 依赖)..." -ForegroundColor Cyan
        cargo build --release --bin jituan
        if ($LASTEXITCODE -ne 0) { throw "编译主程序失败！" }
        Copy-Item "D:\Rust\target\release\jituan.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 GUI 插件..." -ForegroundColor Cyan
        cargo build --release --features gui --bin jituan-gui
        if ($LASTEXITCODE -ne 0) { throw "编译 GUI 插件失败！" }
        Copy-Item "D:\Rust\target\release\jituan-gui.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 CLI 前端 (含 P2P)..." -ForegroundColor Cyan
        cargo build --release --features cli,p2p --bin jituan-cli
        if ($LASTEXITCODE -ne 0) { throw "编译 CLI 失败！" }
        Copy-Item "D:\Rust\target\release\jituan-cli.exe" -Destination "$releaseDir\" -Force

        Write-Host "-> 编译 P2P 引擎插件..." -ForegroundColor Cyan
        cargo build --release --features p2p --bin jituan-p2p
        if ($LASTEXITCODE -ne 0) { throw "编译插件失败！" }
        Copy-Item "D:\Rust\target\release\jituan-p2p.exe" -Destination "$releaseDir\" -Force

        # 体积汇总，方便判断 feature 隔离是否生效
        Write-Host "`n[产物体积]" -ForegroundColor Cyan
        Get-ChildItem "$releaseDir\jituan*.exe" |
            Sort-Object Name |
            ForEach-Object { Write-Host ("  {0,-22} {1,8:N2} MB" -f $_.Name, ($_.Length / 1MB)) }
    } else {
        Write-Host "`n[1/5] 跳过编译（复用 $releaseDir 中的已有产物）" -ForegroundColor Yellow
        $required = @("jituan.exe", "jituan-gui.exe", "jituan-cli.exe", "jituan-p2p.exe")
        foreach ($exe in $required) {
            if (-not (Test-Path "$releaseDir\$exe")) { throw "缺少产物 $releaseDir\$exe，无法重新打包。请改用模式 1 或 2。" }
        }
    }

    # ==================== 4. 准备打包文件（仅 $doPackage） ====================
    if ($doPackage) {
        Write-Host "`n[2/5] 正在准备打包文件..." -ForegroundColor Yellow
        if (Test-Path "LICENSE") { Copy-Item "LICENSE" -Destination $releaseDir -Force }
        if (Test-Path "NOTICE")  { Copy-Item "NOTICE"  -Destination $releaseDir -Force }
    } else {
        Write-Host "`n[2/5] 跳过准备打包文件（模式 $Mode）" -ForegroundColor Yellow
    }

    # ==================== 5. Inno Setup 打包（仅 $doPackage） ====================
    if ($doPackage) {
        Write-Host "`n[3/5] 正在调用 Inno Setup 生成安装包..." -ForegroundColor Yellow
        $isccPath = "D:\Inno Setup 6\ISCC.exe"
        if (-not (Test-Path $isccPath)) { throw "找不到 Inno Setup，请检查路径：$isccPath" }
        & $isccPath "installer\JiTuan.iss"
        if ($LASTEXITCODE -ne 0) { throw "Inno Setup 编译失败。" }

        if (-not (Test-Path $exePath)) { throw "找不到生成的安装包：$exePath" }
        Write-Host "[成功] 安装包已生成：$exePath" -ForegroundColor Green
    } else {
        Write-Host "`n[3/5] 跳过打包（模式 $Mode）" -ForegroundColor Yellow
    }

    # ==================== 6. 发版前置检查 + Git 推送（仅 $doRelease） ====================
    if ($doRelease) {
        if (-not (Test-Path $exePath)) { throw "找不到安装包 $exePath，无法发版。请先运行模式 2 生成安装包。" }

        $secretPath = "..\secret.txt"
        if (-not (Test-Path $secretPath)) { throw "未找到 $secretPath，请把 Token 放在上一级目录。" }
        $token = (Get-Content $secretPath -Raw).Trim()
        if ([string]::IsNullOrEmpty($token)) { throw "读取 Token 失败，secret.txt 内容为空。" }

        Write-Host "`n[4/5] 正在推送到 AtomGit..." -ForegroundColor Yellow
        git add .
        git diff-index --quiet HEAD
        if ($LASTEXITCODE -ne 0) { git commit -m "chore: release $tag" } else { Write-Host "[Git] 无文件变更，跳过提交。" }
        git tag -f $tag

        $pushUrl = "https://oauth2:${token}@atomgit.com/choked-up-now/JTWin.git"
        git push $pushUrl main -f
        git push $pushUrl $tag -f
        if ($LASTEXITCODE -ne 0) {
            Write-Host "[警告] Git 推送失败，可能是因为没有文件变更或权限问题。" -ForegroundColor Yellow
        } else {
            Write-Host "[成功] 代码和 Tag 已成功推送到 AtomGit。" -ForegroundColor Green
        }
    } else {
        Write-Host "`n[4/5] 跳过 Git 推送（模式 $Mode）" -ForegroundColor Yellow
    }

    # ==================== 7. 创建 Release + 上传附件（仅 $doRelease） ====================
    if ($doRelease) {
        Write-Host "`n[5/5] 正在创建 AtomGit Release 并上传附件..." -ForegroundColor Yellow

        $headers = @{ "PRIVATE-TOKEN" = $token }
        $apiBase = "https://api.atomgit.com/api/v5"
        $repoOwner = "choked-up-now"
        $repoName = "JTWin"
        $releaseApiUrl = "${apiBase}/repos/${repoOwner}/${repoName}/releases"

        Write-Host "[信息] 正在创建 Release..."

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
            Write-Host "[信息] 检测到预发布版本标签 ($version)，将标记为 Pre-release。" -ForegroundColor Yellow
            $bodyObject["prerelease"] = $true
            $bodyObject["release_status"] = "pre"
        } else {
            Write-Host "[信息] 正式版本 ($version)，将标记为 Latest。" -ForegroundColor Green
            $bodyObject["prerelease"] = $false
            $bodyObject["release_status"] = "latest"
        }

        $jsonBody = $bodyObject | ConvertTo-Json -Depth 10
        $utf8Bytes = [System.Text.Encoding]::UTF8.GetBytes($jsonBody)

        try {
            $response = Invoke-RestMethod -Uri $releaseApiUrl -Method Post -Headers $headers -ContentType "application/json; charset=utf-8" -Body $utf8Bytes -ErrorAction Stop
            Write-Host "[成功] Release 创建成功！" -ForegroundColor Green
        } catch {
            $statusCode = if ($_.Exception.Response) { [int]$_.Exception.Response.StatusCode } else { 0 }
            if ($statusCode -eq 409) {
                Write-Host "[警告] Release 已存在，尝试更新已有 Release 标记..." -ForegroundColor Yellow
                $updateApiUrl = "${apiBase}/repos/${repoOwner}/${repoName}/releases/${tag}"
                try {
                    $patchResponse = Invoke-RestMethod -Uri $updateApiUrl -Method Patch -Headers $headers -ContentType "application/json; charset=utf-8" -Body $utf8Bytes -ErrorAction Stop
                    Write-Host "[成功] 已有 Release 已更新！" -ForegroundColor Green
                } catch {
                    Write-Host "[警告] 无法更新已有 Release 标记，继续执行上传。" -ForegroundColor Yellow
                }
            } else {
                throw "创建 Release 失败: $($_.Exception.Message)"
            }
        }

        # 8. 上传附件
        $fileName = Split-Path $exePath -Leaf
        Write-Host "[信息] 正在获取附件上传地址..."
        $uploadUrlApi = "${apiBase}/repos/${repoOwner}/${repoName}/releases/${tag}/upload_url?file_name=${fileName}"

        try {
            $uploadMeta = Invoke-RestMethod -Uri $uploadUrlApi -Method Get -Headers $headers -ErrorAction Stop
            $signedUrl = $uploadMeta.url
            $uploadHeaders = @{}
            $uploadMeta.headers.PSObject.Properties | ForEach-Object { $uploadHeaders[$_.Name] = $_.Value }

            Write-Host "[信息] 正在上传安装包（PUT 请求）..."

            # PS7 下 System.Net.Http 默认加载，无需 Add-Type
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
                Write-Host "[成功] 附件上传成功！" -ForegroundColor Green
                Write-Host "=========================================" -ForegroundColor Cyan
                Write-Host "🎉 发版流程圆满结束！" -ForegroundColor Cyan
                Write-Host "=========================================" -ForegroundColor Cyan
            } else {
                throw "附件上传失败（状态码: $($result.StatusCode)），服务器返回: $resultJson"
            }
        } catch {
            Write-Host "[错误] 上传过程发生异常: $($_.Exception.Message)" -ForegroundColor Red
        } finally {
            if ($fileStream) { $fileStream.Dispose() }
            if ($client) { $client.Dispose() }
        }
    } else {
        Write-Host "`n[5/5] 跳过 Release 上传（模式 $Mode）" -ForegroundColor Yellow
        Write-Host "=========================================" -ForegroundColor Cyan
        Write-Host "构建完成（未发版）。产物位于：$releaseDir 及 $exePath" -ForegroundColor Cyan
        Write-Host "=========================================" -ForegroundColor Cyan
    }

} catch {
    Write-Host "`n❌ [致命错误] $($_.Exception.Message)" -ForegroundColor Red
}

Read-Host "`n按回车键退出..."