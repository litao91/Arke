// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.


// Build-only adapter for GPUI's fxc arguments on hosts with a Windows Direct3D
// compiler but no SDK fxc.exe. The release renderer includes only the DXBC bytes.
#include <d3dcompiler.h>
#include <stdio.h>
#include <stdlib.h>

int wmain(int argc, wchar_t **argv) {
    if (argc != 12) return 2;
    char entry[128], target[32];
    if (wcstombs(entry, argv[4], sizeof(entry)) >= sizeof(entry) ||
        wcstombs(target, argv[2], sizeof(target)) >= sizeof(target)) {
        return 2;
    }

    HMODULE library = LoadLibraryW(argv[11]);
    auto compile = library ? reinterpret_cast<decltype(&D3DCompileFromFile)>(
        GetProcAddress(library, "D3DCompileFromFile")) : nullptr;
    if (!compile) {
        fwprintf(stderr, L"Cannot load D3DCompileFromFile from %ls\n", argv[11]);
        return 1;
    }
    ID3DBlob *code = nullptr;
    ID3DBlob *errors = nullptr;
    HRESULT result = compile(argv[10], nullptr, D3D_COMPILE_STANDARD_FILE_INCLUDE,
                             entry, target, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &errors);
    if (errors) {
        fwrite(errors->GetBufferPointer(), 1, errors->GetBufferSize(), stderr);
        errors->Release();
    }
    if (FAILED(result)) {
        fprintf(stderr, "Shader compilation failed (%08lx)\n", result);
        return 1;
    }
    FILE *header = _wfopen(argv[6], L"wb");
    if (!header) return 1;

    fprintf(header, "const BYTE %ls[] = {", argv[8]);
    auto bytes = static_cast<const unsigned char *>(code->GetBufferPointer());
    for (size_t i = 0; i < code->GetBufferSize(); ++i) {
        fprintf(header, "%u,", bytes[i]);
    }
    code->Release();
    fprintf(header, "};\n");
    bool failed = ferror(header);
    return fclose(header) || failed ? 1 : 0;
}
