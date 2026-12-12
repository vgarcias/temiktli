<%@ Page Title="Inicio" Language="C#" AutoEventWireup="true" CodeBehind="Default.aspx.cs" Inherits="Sitio.Default" %>
<!DOCTYPE html>
<html lang="es">
<head runat="server">
    <meta charset="utf-8">
    <title><%: Page.Title %> - Sitio</title>
    <link rel="stylesheet" href="css/sitio.css">
</head>
<body>
    <form id="form1" runat="server">
        <h1>Bienvenido</h1>
        <p>Primer párrafo de texto simple.</p>
        <p class="nota">Segundo párrafo, también sencillo.</p>
        <p>Hoy es <%= DateTime.Now %>.</p>
        <asp:Label ID="Mensaje" runat="server" Text="Hola" />
        <img src="~/img/a.png" alt="Logotipo del sitio">
    </form>
</body>
</html>
