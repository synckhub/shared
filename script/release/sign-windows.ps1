# SPDX-License-Identifier: Apache-2.0
# Signs one file with Synergy's certificate.
param([Parameter(Mandatory = $true)][string]$FilePath)

$ErrorActionPreference = 'Stop'
Import-Module TrustedSigning -RequiredVersion 0.5.8
$file = Get-Item -LiteralPath $FilePath
$catalog = Join-Path $file.DirectoryName ("signing-" + [guid]::NewGuid() + ".txt")
try {
    [IO.File]::WriteAllText($catalog, $file.Name + [Environment]::NewLine)
    $options = @{
        Endpoint = $env:AZURE_ARTIFACT_SIGNING_ENDPOINT
        CodeSigningAccountName = $env:AZURE_ARTIFACT_SIGNING_ACCOUNT_NAME
        CertificateProfileName = $env:AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE_NAME
        FilesCatalog = $catalog
        FileDigest = 'SHA256'
        TimestampRfc3161 = 'http://timestamp.acs.microsoft.com'
        TimestampDigest = 'SHA256'
        ExcludeWorkloadIdentityCredential = $true
        ExcludeManagedIdentityCredential = $true
        ExcludeSharedTokenCacheCredential = $true
        ExcludeVisualStudioCredential = $true
        ExcludeVisualStudioCodeCredential = $true
        ExcludeAzurePowerShellCredential = $true
        ExcludeAzureDeveloperCliCredential = $true
        ExcludeInteractiveBrowserCredential = $true
    }
    Invoke-TrustedSigning @options
    $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName
    if ($signature.Status -ne 'Valid' -or -not $signature.TimeStamperCertificate) {
        throw "Missing valid timestamped Authenticode signature on $($file.Name): $($signature.Status)"
    }
} finally {
    if (Test-Path -LiteralPath $catalog) {
        Remove-Item -LiteralPath $catalog
    }
}
