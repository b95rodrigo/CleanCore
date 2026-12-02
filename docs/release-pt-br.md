# Publicação do CleanCore PT-BR

O repositório de destino é `b95rodrigo/CleanCore`. Não é necessário configurar chaves ou Secrets de assinatura. O workflow usa o GITHUB_TOKEN fornecido pelo GitHub Actions para publicar.

## Primeiro envio

Instale Git e GitHub CLI, autentique-se com `gh auth login` e execute `gh auth refresh -h github.com -s workflow`. Extraia o ZIP e abra PowerShell na raiz do projeto. Execute:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\Publicar-CleanCore.ps1
```

O script exige um repositório remoto vazio e não força nenhum push. A tag `v0.2.15` aciona a compilação e a publicação. Acompanhe em https://github.com/b95rodrigo/CleanCore/actions.

## Próximas versões

Atualize a versão em Cargo.toml e Cargo.lock, faça commit e push. Crie e envie uma tag que corresponda à versão, por exemplo `v0.2.16`. O workflow cria a release após a compilação e verificação dos hashes. Não crie a release manualmente antes do workflow.

## Segurança

Os arquivos são distribuídos sem assinatura Minisign nem Authenticode. O atualizador exige HTTPS, URLs do repositório esperado e SHA-256 válido para o pacote. Isso detecta corrupção e divergência de arquivos, mas não impede que quem controla uma release altere o pacote e os hashes juntos. Proteja a conta GitHub com autenticação multifator. O Windows pode avisar sobre editor desconhecido. A licença e os créditos originais são preservados.
