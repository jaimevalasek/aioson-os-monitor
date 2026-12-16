# Cache ocioso do Pillow no Windows

O Monitor pode pedir a um trabalho de imagens que devolva blocos livres mantidos pelo Pillow. A integração é opcional. A tela **Saúde** continua mostrando a pressão de memória e os freios em trabalhos sem o adaptador.

A combinação validada é CPython 3.12.2 de 64 bits com Pillow 12.3.0, em um processo individual `python.exe` reconhecido como trabalho do Play. O adaptador exige que o trabalho já use um [pool de blocos do Pillow](https://pillow.readthedocs.io/en/stable/reference/block_allocator.html). O pool vem desativado por padrão. Mantenha a configuração normal do seu trabalho.

## Como oferecer o cache

Coloque [pillow_idle.py](./pillow_idle.py) junto ao código do trabalho. Use o contexto apenas na espera entre tarefas, quando nenhuma outra thread estiver processando imagens.

```python
from pillow_idle import offer_idle_cache

while True:
    with offer_idle_cache():
        job = queue.get()
    if job is None:
        break
    process_image(job)
```

O trabalho anuncia a disponibilidade somente quando há blocos livres. Durante a espera, um pedido local pode chamar `Image.core.clear_cache()` uma vez. Ao sair do contexto, o adaptador fecha os eventos antes de iniciar o próximo trabalho. O Monitor não precisa abrir uma porta, receber arquivos ou executar comandos dentro do Python.

## Como conferir

Em **Saúde**, veja o sinal que iniciou o episódio, a resposta do trabalho e a RAM disponível nas três leituras. A confirmação de descarte informa que o Pillow esvaziou o pool. A variação da RAM também depende de outros programas.

**Pausar alívio preventivo** impede novos pedidos e solta o freio adicional. **Nunca tocar** exclui o trabalho dessa política. As regras anteriores de proteção e emergência continuam valendo.
