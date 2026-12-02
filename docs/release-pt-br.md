# Publicação do CleanCore PT-BR

O repositório de destino é `b95rodrigo/CleanCore`. Não é necessário configurar chaves ou Secrets de assinatura. O workflow usa o GITHUB_TOKEN fornecido pelo GitHub Actions para publicar.

## Publicação automática para Windows x64

Após enviar o código à branch `main`, a CI verifica a formatação, compila e executa os testes Windows. Se todos forem aprovados, o workflow gera o instalador EXE, o ZIP portátil e SHA256SUMS.txt, cria a tag correspondente ao Cargo.toml e publica a release. Não há compilação nem testes Linux neste fork.

## Próximas versões

Atualize a versão em Cargo.toml e Cargo.lock, faça commit e push para main. A publicação é automática e não substitui releases existentes. Também é possível executar o workflow Release manualmente em main ou enviar uma tag correspondente à versão. Acompanhe em https://github.com/b95rodrigo/CleanCore/actions.

## Segurança

Os arquivos são distribuídos sem assinatura Minisign nem Authenticode. O atualizador exige HTTPS, URLs do repositório esperado e SHA-256 válido para o pacote. Isso detecta corrupção e divergência de arquivos, mas não impede que quem controla uma release altere o pacote e os hashes juntos. Proteja a conta GitHub com autenticação multifator. O Windows pode avisar sobre editor desconhecido. A licença e os créditos originais são preservados.
