# Resolve-Path сохраняет старое написание пути, если junction расположен выше
# скилла. На Windows ResolveLinkTarget(true) раскрывает всю цепочку ссылки.
function Test-AisSkillTarget([System.IO.DirectoryInfo]$Link, [System.IO.DirectoryInfo]$Canon) {
    if (!$Link.Exists -or !$Canon.Exists -or !$Link.LinkTarget) { return $false }
    $target = $Link.ResolveLinkTarget($true)
    if (!$target -or !$target.Exists) { return $false }
    $expected = $Canon.ResolveLinkTarget($true) ?? $Canon
    if (!$expected.Exists) { return $false }
    if ($IsWindows) {
        return $target.FullName -eq $expected.FullName
    }
    return $target.FullName -ceq $expected.FullName
}
